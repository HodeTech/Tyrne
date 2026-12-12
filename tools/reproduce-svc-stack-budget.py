#!/usr/bin/env python3
"""Rebuild the recorded QEMU SVC stack evidence in a disposable source export."""

import argparse
import hashlib
import os
from pathlib import Path
import re
import subprocess
import tempfile

SOURCE = "24b3a74b99276d485b191fcd90781b3663709d9c"
TRAP_BYTES = 800
STACK_BYTES = 4096
FEATURES = (
    ("default", ""),
    ("console", "debug-console"),
    ("perf-only", "perf-bench"),
    ("paired", "perf-bench,debug-console"),
)


def verify(directory, stem, entry="syscall_entry", spill=TRAP_BYTES, limit=STACK_BYTES):
    functions = {}
    names = {}
    mangled = {}
    symbols = {}
    fixed_frames = {}
    resolved_calls = set()
    measured_prologues = set()

    for line in (directory / f'{stem}.sym-demangled').read_text().splitlines():
        if match := re.fullmatch(r'([a-f0-9]+) ([a-f0-9]+) [tT] (.+)', line):
            symbols[match[3]] = int(match[1], 16)
    for line in (directory / f'{stem}.dis').read_text().splitlines():
        if match := re.fullmatch(r'([a-f0-9]+) <(.*)>:', line):
            names[int(match[1], 16)] = match[2]
    address = None
    for line in (directory / f'{stem}.mangled.dis').read_text().splitlines():
        if match := re.fullmatch(r'([a-f0-9]+) <(.*)>:', line):
            address = int(match[1], 16)
            functions[address] = []
            mangled[match[2]] = address
        elif match := re.match(r'([a-f0-9]+):\s+(\S+)\s*(.*)', line):
            assert address is not None
            functions[address].append((int(match[1], 16), match[2], match[3].split('//')[0].strip()))
    fields = re.findall(r'Functions: \[(.*)\]\s*Size: (0x[0-9a-fA-F]+)', (directory / f'{stem}.stack').read_text())
    for symbol_list, frame in fields:
        for symbol in symbol_list.split(', '):
            if symbol in mangled:
                fixed_frames[mangled[symbol]] = int(frame, 16)

    def exact(symbol):
        return symbols[symbol]

    def prefix(symbol):
        matched, = [address for name, address in symbols.items() if name.startswith(symbol)]
        return matched

    uart_name = '<tyrne_bsp_qemu_virt::console::Pl011Uart as tyrne_hal::console::Console>::write_bytes'
    silent_name = '<tyrne_bsp_qemu_virt::run::mode::Silent as tyrne_hal::console::Console>::write_bytes'
    writer_name = '<tyrne_hal::console::FmtWriter as core::fmt::Write>'
    for symbol in (uart_name, silent_name, writer_name + '::write_str', writer_name + '::write_char',
                   '<u64 as core::fmt::Display>::fmt', 'tyrne_bsp_qemu_virt::cpu::context_switch_asm'):
        aliases = [(name, address) for name, address in symbols.items() if name.startswith(symbol)]
        for name, address in aliases:
            names[address] = name

    walker = 'tyrne_bsp_qemu_virt::mmu::walk_or_alloc_table'
    inlined = 'tyrne_bsp_qemu_virt::mmu::walk_and_install_leaf'
    provider = ' as tyrne_hal::mmu::FrameProvider>::alloc_frame'

    def resolve_indirect(function, operation, register, previous):
        if function in (walker, inlined) and entry == 'tyrne_run_ready' and stem.endswith(('-memory', '-memory-console')):
            if function == walker:
                assert (operation, register) == ('blr', 'x8') and previous == ('ldr', 'x8, [x22, #0x18]'), previous
            else:
                assert (operation, register) == ('blr', 'x6')
            return prefix('<tyrne_bsp_qemu_virt::mmu::shared::owner::Tables' + provider)
        if 'syscall::dispatch::dispatch' in function and operation == 'blr' and register == 'x8':
            assert previous == ('ldr', 'x8, [x8, #0x18]'), previous
            return exact(uart_name)
        if function.startswith(writer_name + '::write_') and operation == 'blr' and register == 'x8':
            assert previous == ('ldr', 'x8, [x8, #0x18]'), previous
            return exact(uart_name)
        if function == 'core::fmt::write':
            if operation == 'blr' and register == 'x8':
                return exact('<u64 as core::fmt::Display>::fmt')
            assert (operation, register) in (('blr', 'x24'), ('br', 'x3')), (function, operation, register)
            return exact(writer_name + '::write_str')
        if function.startswith('<core::fmt::Formatter>::pad_integral'):
            if operation == 'br' and register == 'x3':
                return exact(writer_name + '::write_str')
            assert operation == 'blr' and register == 'x8', (function, operation, register)
            assert previous[0] == 'ldr', previous
            slot = previous[1].split(', ')[-1]
            assert slot in ('#0x18]', '#0x20]'), previous
            return prefix(writer_name + '::write_char') if slot == '#0x20]' else exact(writer_name + '::write_str')
        raise ValueError(('unresolved indirect call', function, operation, register))

    def fixed_prologue(function, instructions):
        # Missing metadata is limited to the precompiled routines and naked switch.
        # Sum immediate fixed SP reservations conservatively, with manual review of
        # their positions and amounts in the disassembly. Unknown SP writes abort.
        if function.endswith('::context_switch_asm'):
            assert [(op, args) for _, op, args in instructions if re.search(r'\bsp\b', args)] == [
                ('mov', 'x8, sp'), ('mov', 'sp, x8')]
            return 0
        frame = 0
        for pc, op, args in instructions:
            if args.startswith('sp,'):
                match = re.fullmatch(r'sp, sp, #(0x[a-f0-9]+|\d+)(, lsl #12)?', args)
                assert match and op in ('sub', 'add'), (function, pc, op, args)
                if op == 'sub':
                    frame += int(match[1], 0) << (12 if match[2] else 0)
            if match := re.search(r'\[sp, #-(0x[a-f0-9]+|\d+)\]!$', args):
                frame += int(match[1], 0)
        return frame

    def bound(address, path=()):
        if address in path:
            raise ValueError(('recursive edge', names[address], path))
        function = names[address]
        if function in ('tyrne_run_fault', 'tyrne_run_failure', 'tyrne_notify_stop', 'tyrne_run_stop'):
            assert not any(re.search(r'\bsp\b', args) or op in ('bl', 'blr') for _, op, args in functions[address])
        if entry == 'syscall_entry' and function.startswith('core::panicking::'):
            # Historical ADR-0048 compatibility budget is for returning SVCs.
            return 0, ()
        if entry != 'syscall_entry' and function == 'tyrne_bsp_qemu_virt::boot_panic':
            # Unreachable after permanent TYRNE_SETUP publication. The
            # compiler panic helpers, handler and run failure tail count.
            assert names[path[-1]] == '__rustc::rust_begin_unwind'
            return 0, ()
        instructions = functions[address]
        callees = set()
        previous_indirect_load = None
        for pc, op, args in instructions:
            if op == 'ldr' and args.startswith('x8, '):
                previous_indirect_load = (op, args)
            if op in ('blr', 'br'):
                target = resolve_indirect(function, op, args, previous_indirect_load)
                targets = {target}
                if function in (walker, inlined):
                    # Masked run phase. The allocator supplies the inventory
                    # before map. The walker only sees Tables or the null
                    # provider used on a non-allocating walk.
                    # Include even the boot PMM in the upper bound.
                    targets.update(addr for name, addr in symbols.items() if provider in name)
                    assert len(targets) == 3
                # The same indirect console call has two possible vtables
                # in run mode. Include even the currently empty peer sink.
                if entry == 'tyrne_svc_entry' and 'syscall::dispatch::dispatch' in function:
                    targets.add(exact(silent_name))
                callees.update(targets)
                for concrete in targets:
                    resolved_calls.add((function, pc, names[concrete]))
            if op in ('bl', 'b') or op.startswith('b.') or op in ('cbz', 'cbnz', 'tbz', 'tbnz'):
                direct = re.search(r'0x([0-9a-f]+) <(.*)>$', args)
                assert direct or op != 'bl', (function, pc, op, args)
                if direct:
                    target = int(direct[1], 16)
                    if target not in functions:
                        assert op != 'bl', (function, pc, op, args)
                    elif target != address:
                        callees.add(target)
        frame = fixed_frames.get(address)
        if frame is None:
            frame = fixed_prologue(function, instructions)
            measured_prologues.add((function, frame))
        longest, chain = max((bound(callee, path + (address,)) for callee in callees), default=(0, ()))
        return frame + longest, ((frame, function),) + chain

    frame, chain = bound(exact(entry))
    total = frame + spill
    if total >= limit:
        raise ValueError(f'{stem}: the {total}-byte bound exhausts the task stack')
    print(f'{stem} {entry}: {total} bytes, {limit - total} bytes margin')
    print('  deepest chain: ' + ' + '.join(f'{size} {name}' for size, name in chain))
    print('  prologue-derived frames:')
    for func, size in sorted(measured_prologues):
        print(f'    {size:3} {func}')
    print('  initialized indirect-call targets:')
    for func, pc, target in sorted(resolved_calls):
        print(f'    {pc:#x} {func} -> {target}')



def run(command, directory, env=None):
    result = subprocess.run(command, cwd=directory, env=env, capture_output=True, check=False)
    if result.returncode:
        raise RuntimeError(f"{command}: exit {result.returncode}\n{result.stderr.decode(errors='replace')}")
    return result.stdout


def capture_image(directory, profile, variant, feature, llvm, output, tested):
    stem = f"{profile}-{variant}"
    target = directory / "target"
    env = {**os.environ, "CARGO_TARGET_DIR": str(target)}
    env.pop("CARGO_INCREMENTAL", None)
    release = ["--release"] if profile == "release" else []
    build = ["kernel-build", *release]
    if feature:
        build.extend(["--features", feature])
    elf = target / "aarch64-unknown-none" / profile / "tyrne-bsp-qemu-virt"
    run(["tools/build-userland.sh", *release], directory, env)
    texts = []
    for flags, label in (([], "stock"), ([
        "--config", 'target.aarch64-unknown-none.rustflags=["-Zemit-stack-sizes"]',
    ], "metadata")):
        run(["cargo", *flags, *build], directory, env)
        code = output / f"{stem}.{label}.text"
        run([llvm / "llvm-objcopy", f"--dump-section=.text={code}", elf], directory)
        texts.append(code.read_bytes())
    if not texts[0] or texts[0] != texts[1]:
        raise ValueError(f"{stem}: stack metadata build changed executable text")
    if tested:
        console = "on" if "debug-console" in feature else "off"
        guest = tested / f"{profile}-{console}.elf"
        observed = output / f"{stem}.tested.text"
        run([llvm / "llvm-objcopy", f"--dump-section=.text={observed}", guest,
             output / "copy.elf"], directory)
        if observed.read_bytes() != texts[0]:
            raise ValueError(f"{stem}: tested guest differs from bounded text")
        print(f"{stem}: tested ELF SHA-256 {hashlib.sha256(guest.read_bytes()).hexdigest()}")
    print(f"{stem}: both .text SHA-256 {hashlib.sha256(texts[0]).hexdigest()}", flush=True)

    disassemble = [llvm / "llvm-objdump", "-d", "--no-show-raw-insn", "--print-imm-hex"]
    commands = {
        "sym-demangled": [llvm / "llvm-nm", "-S", "-n", "-C", elf],
        "dis": [*disassemble, "--demangle", elf],
        "mangled.dis": [*disassemble, elf],
        "stack": [llvm / "llvm-readobj", "--stack-sizes", elf],
    }
    for suffix, command in commands.items():
        (output / f"{stem}.{suffix}").write_bytes(run(command, directory))
    if feature.startswith(("preempt", "remote-ipc", "memory-check")):
        for entry, spill in (("tyrne_run_ready", 832), ("tyrne_timer_entry", 832),
                             ("tyrne_svc_entry", 832), ("tyrne_idle_check", 832)):
            verify(output, stem, entry, spill, 16384 - 16)
    elif feature.startswith("irq-check"):
        # The only interrupted EL1 code is stackless. The terminal
        # continuation runs after ERET with all masks set and a fresh SP.
        for entry, spill in (("tyrne_run_ready", 832), ("tyrne_timer_entry", 832), ("tyrne_irq_finish", 0)):
            verify(output, stem, entry, spill, 16384 - 16)
    else:
        verify(output, stem)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--revision", default=SOURCE, help="Git revision to rebuild and review")
    parser.add_argument("--irq", action="store_true", help="check the isolated C3 IRQ and terminal stacks")
    parser.add_argument("--preempt", action="store_true", help="bound C3 preemptive run-mode stacks")
    parser.add_argument("--memory", action="store_true", help="bound C5 shared-memory and run-mode stacks")
    parser.add_argument("--remote", action="store_true", help="bound C4 run-mode stacks")
    parser.add_argument("--tested", type=Path, help="compare the test-irq.sh guest images with bounded text")
    args = parser.parse_args()
    if args.tested:
        if not (args.irq or args.preempt or args.remote or args.memory):
            parser.error("--tested requires --irq, --preempt, --remote or --memory")
        args.tested = args.tested.resolve()
    if not __debug__:
        parser.error("run without Python optimization so verification assertions are enabled")
    repository = Path(__file__).resolve().parent.parent
    revision = run(["git", "rev-parse", "--verify", f"{args.revision}^{{commit}}"], repository).decode().strip()
    source = run(["git", "archive", revision], repository)
    with tempfile.TemporaryDirectory(prefix="tyrne-svc-stack-") as temp:
        directory = Path(temp)
        subprocess.run(["tar", "-xf", "-"], cwd=directory, input=source, check=True)
        target_libdir = run(["rustc", "--print", "target-libdir"], directory).decode().strip()
        llvm = Path(target_libdir).parent / "bin"
        output = directory / "evidence"
        output.mkdir()
        print(f"Executable source {revision}", flush=True)
        features = (("irq", "irq-check"), ("irq-console", "irq-check,debug-console")) if args.irq else FEATURES
        if args.preempt:
            if args.irq:
                parser.error("select only one run mode")
            features = (("preempt", "preempt"), ("preempt-console", "preempt,debug-console"))
        if args.remote:
            if args.irq or args.preempt:
                parser.error("select only one run mode")
            features = (("remote", "remote-ipc"), ("remote-console", "remote-ipc,debug-console"))
        if args.memory:
            if args.irq or args.preempt or args.remote:
                parser.error("select only one run mode")
            features = (("memory", "memory-check"), ("memory-console", "memory-check,debug-console"))
        for profile in ("debug", "release"):
            for variant, feature in features:
                capture_image(directory, profile, variant, feature, llvm, output, args.tested)


if __name__ == "__main__":
    main()
