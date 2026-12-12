// ADR-0053. Two position-independent EL0 images. X0-X8 and NZCV only.
// Slots 0 and 1 are request and reply in both tables. The first
// round-trip moves the same TRANSFER-only root in slot 2 both ways.
// The second carries no capability. No memory, MMIO or timer access.
.pushsection .rodata.ipc_users, "a"
.balign 4

.macro transmit endpoint, label
    mov x0, #\endpoint
    mov x1, #\label
    mov x2, #0x31
    mov x3, #0x32
    mov x4, #0x33
    mov x8, #1
    svc #0
    cbnz x0, 99f
    cmp x1, #1
    b.hi 99f
.endm

.macro collect endpoint, label
10:
    mov x0, #\endpoint
    mov x8, #2
    svc #0
    cbz x0, 11f
    cmp x0, #0x204        // still waiting, QueueFull
    b.ne 99f
    b 12f
11:
    cbz x1, 13f
    cmp x1, #1            // Pending
    b.ne 99f
12:
    mov x0, #0x55
    mov x8, #3
    svc #0
    cbnz x0, 99f
    b 10b
13:
    cmp x2, #\label
    b.ne 99f
    cmp x3, #0x31
    b.ne 99f
    cmp x4, #0x32
    b.ne 99f
    cmp x5, #0x33
    b.ne 99f
.endm

.macro finish
    mov x0, #0xc4
    mov x8, #4
    svc #0
99:
    brk #0
.endm

.global tyrne_ipc_client
tyrne_ipc_client:
    mov x0, #0
    mov x5, #0           // the channel cannot itself be transferred
    mov x8, #1
    svc #0
    cmp x0, #0x205
    b.ne 99f
    mov x5, #2
    transmit 0, 0x41
    collect 1, 0x51
    sub x6, x6, #16, lsl #12
    cmp x6, #2           // same local slot, new generation
    b.ne 99f
    mov x5, #-1
    transmit 0, 0x42
    collect 1, 0x52
    cmn x6, #1
    b.ne 99f
    finish
    .space 512 - (. - tyrne_ipc_client), 0

.global tyrne_ipc_server
tyrne_ipc_server:
    collect 0, 0x41
    cmp x6, #2
    b.ne 99f
    mov x5, x6
    transmit 1, 0x51
    collect 0, 0x42
    cmn x6, #1
    b.ne 99f
    mov x5, #-1
    transmit 1, 0x52
    finish
    .space 512 - (. - tyrne_ipc_server), 0
.popsection
