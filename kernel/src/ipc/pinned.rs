//! ADR-0052 single-receiver bindings. Keep the arena, all live
//! assignments and quarantined capabilities under one exclusive borrow.
use super::{
    ipc_cancel_recv, ipc_recv, send_checked, validate_ep_cap, CapHandle, CapObject, CapRights,
    Capability, CapabilityTable, EndpointArena, EndpointHandle, EndpointState, IpcError, IpcQueues,
    Message, RecvOutcome, SendOutcome, ENDPOINT_ARENA_CAPACITY,
};
use crate::obj::{endpoint::create_endpoint, Endpoint, TaskHandle};

/// Trusted scheduler identity. The Task handle includes its generation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Owner {
    /// Pinned CPU of this registration.
    pub cpu: usize,
    /// Live task in the frozen arena.
    pub task: TaskHandle,
}

#[derive(Clone, Copy)]
struct Assignment {
    ep: EndpointHandle,
    owner: Owner,
    sealed: bool,
}

/// Exclusive endpoint domain for non-migrating callers. All assignments
/// and their slots survive retirement. No transfer of receive authority.
#[derive(Default)]
pub struct PinnedIpc {
    pub(crate) arena: EndpointArena,
    pub(crate) queues: IpcQueues,
    assignments: [Option<Assignment>; ENDPOINT_ARENA_CAPACITY],
}

impl PinnedIpc {
    /// Create a fresh one-way pair during exclusive boot. The grant is
    /// issued only to the two supplied tables. Neither right is delegable.
    /// Return None if preflight cannot reserve the endpoint and both slots.
    /// The two exclusive table borrows are disjoint. `insert_root` can only
    /// fail for lack of capacity, checked here against the same free lists.
    pub fn grant(
        &mut self,
        sender: &mut CapabilityTable,
        receiver: &mut CapabilityTable,
        owner: Owner,
    ) -> Option<(CapHandle, CapHandle)> {
        if sender.is_full() || receiver.is_full() {
            return None;
        }
        let ep = create_endpoint(&mut self.arena, Endpoint::new(0)).ok()?;
        let index = usize::from(ep.slot().index());
        let object = CapObject::Endpoint(ep);
        let send = sender
            .insert_root(Capability::new(CapRights::SEND, object))
            .ok()?;
        let recv = receiver
            .insert_root(Capability::new(CapRights::RECV, object))
            .ok()?;
        self.assignments[index] = Some(Assignment {
            ep,
            owner,
            sealed: false,
        });
        Some((send, recv))
    }

    fn check_receiver(
        &self,
        owner: Owner,
        cap: CapHandle,
        table: &CapabilityTable,
    ) -> Result<(), IpcError> {
        let ep = validate_ep_cap(table, cap, CapRights::RECV)?;
        if Self::receiver(&self.assignments, ep)? == owner {
            Ok(())
        } else {
            Err(IpcError::MissingRight)
        }
    }

    fn receiver(assignments: &[Option<Assignment>], ep: EndpointHandle) -> Result<Owner, IpcError> {
        assignments
            .get(usize::from(ep.slot().index()))
            .copied()
            .flatten()
            .filter(|a| a.ep == ep && !a.sealed)
            .map(|a| a.owner)
            .ok_or(IpcError::StaleHandle)
    }

    /// Complete preflight and commit before returning an eligible notification target.
    ///
    /// # Errors
    ///
    /// Same precedence as the cooperative primitive. A sealed endpoint is stale.
    pub fn send(
        &mut self,
        cap: CapHandle,
        table: &mut CapabilityTable,
        msg: Message,
        transfer: Option<CapHandle>,
    ) -> Result<(SendOutcome, Owner), IpcError> {
        send_checked(
            &mut self.arena,
            &mut self.queues,
            cap,
            table,
            msg,
            transfer,
            |ep| Self::receiver(&self.assignments, ep),
        )
    }

    /// Register or collect only for the exact live receiver.
    ///
    /// # Errors
    ///
    /// A mismatched registration lacks receive authority. Preserve pending
    /// delivery and its capability if the receiver table is full.
    pub fn recv(
        &mut self,
        owner: Owner,
        cap: CapHandle,
        table: &mut CapabilityTable,
    ) -> Result<RecvOutcome, IpcError> {
        self.check_receiver(owner, cap, table)?;
        ipc_recv(&mut self.arena, &mut self.queues, cap, table)
    }

    /// Decide whether a voluntary yield may defer this exact receiver
    /// until delivery or the next tick. Inspect all assignments under the
    /// transaction lock. An undrained delivery always takes priority.
    #[must_use]
    pub fn can_defer(&mut self, owner: Owner) -> bool {
        let mut waiting = false;
        for a in self
            .assignments
            .iter()
            .flatten()
            .filter(|a| a.owner == owner && !a.sealed)
        {
            match self.queues.peek_state(a.ep) {
                EndpointState::RecvWaiting => waiting = true,
                EndpointState::Idle => {}
                EndpointState::RecvComplete { .. } | EndpointState::SendPending { .. } => {
                    return false
                }
            }
        }
        waiting
    }

    /// Host model only in Phase C. Cancel only this registration's uncompleted wait.
    ///
    /// # Errors
    ///
    /// A mismatched or stale owner cannot affect the queue.
    pub fn cancel(
        &mut self,
        owner: Owner,
        cap: CapHandle,
        table: &CapabilityTable,
    ) -> Result<(), IpcError> {
        self.check_receiver(owner, cap, table)?;
        ipc_cancel_recv(&mut self.arena, &mut self.queues, cap, table)
    }

    /// Seal every assigned endpoint before retirement. Completed messages
    /// and any transferred capability stay quarantined in their live slots.
    /// Return true only if every assigned queue was already idle. A repeated
    /// retirement cannot turn a quarantined message into a completed delivery.
    pub fn retire(&mut self, owner: Owner) -> bool {
        let mut drained = true;
        for assignment in self.assignments.iter_mut().flatten() {
            if assignment.owner == owner {
                let state = self.queues.state_of(assignment.ep);
                drained &= matches!(state, EndpointState::Idle);
                if matches!(state, EndpointState::RecvWaiting) {
                    *state = EndpointState::Idle;
                }
                assignment.sealed = true;
            }
        }
        drained
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "fixed host fixtures")]
mod tests {
    use super::{
        CapHandle, CapObject, CapRights, Capability, CapabilityTable, EndpointState, IpcError,
        Message, Owner, PinnedIpc, RecvOutcome, SendOutcome, TaskHandle,
    };

    fn owner(cpu: usize, generation: u32) -> Owner {
        Owner {
            task: TaskHandle::test_handle(1, generation),
            cpu,
        }
    }

    fn transfer(table: &mut CapabilityTable) -> CapHandle {
        table
            .insert_root(Capability::new(
                CapRights::TRANSFER,
                CapObject::Task(owner(0, 1).task),
            ))
            .unwrap()
    }

    #[test]
    fn any_delivery_prevents_deferral_even_with_another_wait() {
        let mut ipc = PinnedIpc::default();
        let (mut tx, mut rx) = (CapabilityTable::new(), CapabilityTable::new());
        let who = owner(1, 7);
        let (send, recv) = ipc.grant(&mut tx, &mut rx, who).unwrap();
        let (_, other) = ipc.grant(&mut tx, &mut rx, who).unwrap();
        assert!(!ipc.can_defer(who));
        assert_eq!(ipc.recv(who, other, &mut rx), Ok(RecvOutcome::Pending));
        assert!(ipc.can_defer(who));
        assert!(!ipc.can_defer(owner(1, 8)));
        for waiting in [false, true] {
            if waiting {
                assert_eq!(ipc.recv(who, recv, &mut rx), Ok(RecvOutcome::Pending));
            }
            ipc.send(send, &mut tx, Message::default(), None).unwrap();
            assert!(!ipc.can_defer(who));
            ipc.recv(who, recv, &mut rx).unwrap();
            assert!(ipc.can_defer(who));
        }
        assert!(!ipc.retire(who));
        assert!(!ipc.can_defer(who));
    }

    #[test]
    fn retirement_and_send_contend_for_one_linearization_point() {
        use crate::sync::{Busy, IrqLock};
        use tyrne_test_hal::FakeCpu;
        for send_first in [false, true] {
            let mut ipc = PinnedIpc::default();
            let (mut tx, mut rx) = (CapabilityTable::new(), CapabilityTable::new());
            let who = owner(1, 7);
            let (send, recv) = ipc.grant(&mut tx, &mut rx, who).unwrap();
            ipc.recv(who, recv, &mut rx).unwrap();
            let token = transfer(&mut tx);
            let ep = ipc.assignments.iter().flatten().next().unwrap().ep;
            let shared = IrqLock::new(ipc);
            let primary = FakeCpu::new();
            let peer = FakeCpu::new();
            let mut offer = |domain: &mut PinnedIpc| {
                domain.send(send, &mut tx, Message::default(), Some(token))
            };
            // Only setup and successful acquisitions tolerate exhausted
            // reservations. A peer under the held lock gets one attempt.
            if send_first {
                shared
                    .test_transaction(&primary, |d| {
                        assert_eq!(shared.try_with(&peer, |p| p.retire(who)), Err(Busy));
                        assert_eq!(offer(d), Ok((SendOutcome::Delivered, who)));
                    })
                    .unwrap();
                shared.test_transaction(&peer, |p| p.retire(who)).unwrap();
            } else {
                shared
                    .test_transaction(&peer, |p| {
                        assert_eq!(shared.try_with(&primary, &mut offer), Err(Busy));
                        p.retire(who);
                    })
                    .unwrap();
                assert_eq!(
                    shared.test_transaction(&primary, offer),
                    Ok(Err(IpcError::StaleHandle))
                );
            }
            assert_eq!(tx.lookup(token).is_err(), send_first);
            shared
                .test_transaction(&peer, |d| {
                    assert_eq!(d.recv(who, recv, &mut rx), Err(IpcError::StaleHandle));
                    assert_eq!(
                        matches!(
                            d.queues.peek_state(ep),
                            EndpointState::RecvComplete { cap: Some(_), .. }
                        ),
                        send_first
                    );
                })
                .unwrap();
        }
    }

    #[test]
    fn exact_owner_controls_wait_cancel_and_delivery_through_retry() {
        let mut ipc = PinnedIpc::default();
        let (mut tx, mut rx) = (CapabilityTable::new(), CapabilityTable::new());
        let who = owner(1, 7);
        let (s, r) = ipc.grant(&mut tx, &mut rx, who).unwrap();
        let msg = Message::default();
        assert_eq!(ipc.recv(who, r, &mut rx), Ok(RecvOutcome::Pending));
        assert_eq!(ipc.recv(who, r, &mut rx), Err(IpcError::QueueFull));
        for wrong in [owner(1, 6), owner(0, 7)] {
            assert_eq!(ipc.cancel(wrong, r, &rx), Err(IpcError::MissingRight));
        }
        assert_eq!(
            ipc.send(s, &mut tx, msg, Some(s)),
            Err(IpcError::InvalidTransferCap)
        );
        let ticket = transfer(&mut tx);
        assert_eq!(
            ipc.send(s, &mut tx, msg, Some(ticket)),
            Ok((SendOutcome::Delivered, who))
        );
        assert!(tx.lookup(ticket).is_err());
        let spare = transfer(&mut tx);
        assert_eq!(
            ipc.send(s, &mut tx, msg, Some(spare)),
            Err(IpcError::QueueFull)
        );
        assert!(tx.lookup(spare).is_ok());
        assert_eq!(
            ipc.recv(owner(1, 8), r, &mut rx),
            Err(IpcError::MissingRight)
        );
        ipc.cancel(who, r, &rx).unwrap();
        let free = transfer(&mut rx);
        while !rx.is_full() {
            transfer(&mut rx);
        }
        assert_eq!(ipc.recv(who, r, &mut rx), Err(IpcError::ReceiverTableFull));
        rx.cap_drop(free).unwrap();
        let result = ipc.recv(who, r, &mut rx).unwrap();
        assert!(
            matches!(result,RecvOutcome::Received{msg:actual,cap:Some(c)} if actual==msg && rx.lookup(c).is_ok())
        );
        assert_eq!(ipc.recv(who, r, &mut rx), Ok(RecvOutcome::Pending));
        ipc.cancel(who, r, &rx).unwrap();
        assert_eq!(
            ipc.send(s, &mut tx, msg, None),
            Ok((SendOutcome::Enqueued, who))
        );
        assert_eq!(
            ipc.recv(who, r, &mut rx),
            Ok(RecvOutcome::Received { msg, cap: None })
        );
    }

    #[test]
    fn retirement_seals_empty_and_waiting_endpoints_and_quarantines_both_delivery_orders() {
        let mut ipc = PinnedIpc::default();
        let (mut tx, mut rx) = (CapabilityTable::new(), CapabilityTable::new());
        let who = owner(1, 3);
        let pairs: [_; 5] = core::array::from_fn(|_| ipc.grant(&mut tx, &mut rx, who).unwrap());
        let msg = Message::default();
        for i in [0, 1, 2] {
            assert_eq!(ipc.recv(who, pairs[i].1, &mut rx), Ok(RecvOutcome::Pending));
        }
        for i in [2, 3] {
            let token = transfer(&mut tx);
            ipc.send(pairs[i].0, &mut tx, msg, Some(token)).unwrap();
            assert!(tx.lookup(token).is_err());
        }
        ipc.retire(owner(1, 2));
        assert_eq!(ipc.recv(who, pairs[0].1, &mut rx), Err(IpcError::QueueFull));
        assert!(!ipc.retire(who));
        assert!(!ipc.retire(who));
        let spare = transfer(&mut tx);
        for (s, r) in pairs {
            assert_eq!(
                ipc.send(s, &mut tx, msg, Some(s)),
                Err(IpcError::InvalidTransferCap)
            );
            assert_eq!(
                ipc.send(s, &mut tx, msg, Some(spare)),
                Err(IpcError::StaleHandle)
            );
            assert!(tx.lookup(spare).is_ok());
            assert_eq!(ipc.recv(who, r, &mut rx), Err(IpcError::StaleHandle));
            assert_eq!(ipc.cancel(who, r, &rx), Err(IpcError::StaleHandle));
        }
        assert!(matches!(ipc.queues.states[0], EndpointState::Idle));
        assert!(matches!(ipc.queues.states[1], EndpointState::Idle));
        assert!(matches!(
            ipc.queues.states[2],
            EndpointState::RecvComplete { cap: Some(_), .. }
        ));
        assert!(matches!(
            ipc.queues.states[3],
            EndpointState::SendPending { cap: Some(_), .. }
        ));
    }
}
