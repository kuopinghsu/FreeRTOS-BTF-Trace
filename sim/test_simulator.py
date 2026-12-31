"""Tests for the simulator, with small guest programs encoded here by hand."""
import fcntl
import os
import pty
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path


HERE = Path(__file__).resolve().parent
BASE = 0x80000000
TOHOST = BASE + 0x1000
FROMHOST = BASE + 0x1040
ZERO, T0, T1, T2, S1, A0, A1, S2 = 0, 5, 6, 7, 9, 10, 11, 18
PC = 32  # its number for GDB

_temp = None
_simulator = None


def setUpModule():
    """Use the simulator named in SIMULATOR, or build one in a temporary folder."""
    global _temp, _simulator
    _simulator = os.environ.get("SIMULATOR")
    if _simulator:
        return
    if not shutil.which("make") or not shutil.which("c++"):
        raise unittest.SkipTest("no C++ compiler")
    _temp = tempfile.TemporaryDirectory()
    subprocess.run(["make", "-C", str(HERE), "BUILD_DIR=" + _temp.name, "CC=cc", "CXX=c++"],
                   check=True, stdout=subprocess.DEVNULL)
    _simulator = os.path.join(_temp.name, "riscv64-sim")


def tearDownModule():
    if _temp is not None:
        _temp.cleanup()


# Instructions

def i_type(op, f3, rd, rs1, imm):
    return (imm & 0xFFF) << 20 | rs1 << 15 | f3 << 12 | rd << 7 | op


def s_type(f3, rs2, rs1, imm):
    return (imm >> 5 & 0x7F) << 25 | rs2 << 20 | rs1 << 15 | f3 << 12 | (imm & 0x1F) << 7 | 0x23


def branch(f3, rs1, rs2, imm):
    return ((imm >> 12 & 1) << 31 | (imm >> 5 & 0x3F) << 25 | rs2 << 20 | rs1 << 15 | f3 << 12
            | (imm >> 1 & 0xF) << 8 | (imm >> 11 & 1) << 7 | 0x63)


def jump(imm):
    return ((imm >> 20 & 1) << 31 | (imm >> 1 & 0x3FF) << 21 | (imm >> 11 & 1) << 20
            | (imm >> 12 & 0xFF) << 12 | 0x6F)


def addi(rd, rs, imm):
    return i_type(0x13, 0, rd, rs, imm)


def slli(rd, rs, count):
    return i_type(0x13, 1, rd, rs, count)


def ori(rd, rs, imm):
    return i_type(0x13, 6, rd, rs, imm)


def ld(rd, rs, imm):
    return i_type(0x03, 3, rd, rs, imm)


def sd(rs2, rs1, imm):
    return s_type(3, rs2, rs1, imm)


def sw(rs2, rs1, imm):
    return s_type(2, rs2, rs1, imm)


def lui(rd, value):
    return value << 12 | rd << 7 | 0x37


def add(rd, rs1, rs2):
    return rs2 << 20 | rs1 << 15 | rd << 7 | 0x33


def xor(rd, rs1, rs2):
    return rs2 << 20 | rs1 << 15 | 4 << 12 | rd << 7 | 0x33


def muldiv_word(f3, rd, rs1, rs2):
    return 1 << 25 | rs2 << 20 | rs1 << 15 | f3 << 12 | rd << 7 | 0x3B


def atomic(f5, rd, rs1, rs2, bits=0):
    """bits: 2 = aq, 1 = rl"""
    return f5 << 27 | bits << 25 | rs2 << 20 | rs1 << 15 | 3 << 12 | rd << 7 | 0x2F


def csrw(number, rs):
    return i_type(0x73, 1, 0, rs, number)


def csrr(rd, number):
    return i_type(0x73, 2, rd, 0, number)


def set_mtvec(handler, mode=0):
    """mtvec = the address of word number `handler`, plus the mode."""
    return [addi(T0, S1, handler * 4 + mode), csrw(0x305, T0)]


def set_timer(when, mstatus):
    """Interrupt this hart at mtime `when` if mstatus has bit 3 (MIE) set."""
    return [lui(T0, 0x02004), addi(T1, ZERO, when), sd(T1, T0, 0), addi(T0, ZERO, 0x80), csrw(0x304, T0),
            addi(T0, ZERO, mstatus), csrw(0x300, T0)]


WFI = 0x10500073
EBREAK = 0x00100073
# s1 = BASE, s2 = TOHOST
SETUP = [addi(S1, ZERO, 1), slli(S1, S1, 31), lui(S2, 1), add(S2, S2, S1)]
# Ends the simulator with a0 as the exit code.
EXIT = [slli(T0, A0, 1), ori(T0, T0, 1), sd(T0, S2, 0), jump(0)]


def console(command, payload=0):
    """t2 = a console request (device 1); send it and leave the answer in a1."""
    return [addi(T2, ZERO, 0x100 | command), slli(T2, T2, 48), ori(T2, T2, payload),
            sd(T2, S2, 0), ld(A1, S2, 0x40), branch(0, A1, ZERO, -4), sd(ZERO, S2, 0x40)]


def syscall(*arguments):
    """A system call: its number and arguments; the result goes to a1."""
    words = [addi(T2, S2, 0x200)]
    for at, value in enumerate(arguments + (0,) * (8 - len(arguments))):
        words += [addi(T0, ZERO, value), sd(T0, T2, 8 * at)]
    return words + [sd(T2, S2, 0), ld(A1, S2, 0x40), branch(0, A1, ZERO, -4), sd(ZERO, S2, 0x40), ld(A1, T2, 0)]


def elf(words):
    """An ELF64 program at BASE with the symbols tohost and fromhost."""
    code = struct.pack("<%dI" % len(words), *words)
    code += bytes(-len(code) % 8)
    names = b"\0tohost\0fromhost\0".ljust(24, b"\0")
    symbols = bytes(24)
    for name, address in ((1, TOHOST), (8, FROMHOST)):
        symbols += struct.pack("<IBBHQQ", name, 0x11, 0, 1, address, 8)
    code_at = 120
    symbols_at = code_at + len(code)
    names_at = symbols_at + len(symbols)
    sections_at = names_at + len(names)
    out = b"\x7fELF" + bytes([2, 1, 1]) + bytes(9)
    out += struct.pack("<HHIQQQIHHHHHH", 2, 243, 1, BASE, 64, sections_at, 0, 64, 56, 1, 64, 3, 0)
    out += struct.pack("<IIQQQQQQ", 1, 7, code_at, BASE, BASE, len(code), 0x3000, 1)
    out += code + symbols + names + bytes(64)
    out += struct.pack("<IIQQQQIIQQ", 0, 2, 0, 0, symbols_at, len(symbols), 2, 1, 1, 24)
    out += struct.pack("<IIQQQQIIQQ", 0, 3, 0, 0, names_at, len(names), 0, 0, 1, 0)
    return out


def packet(data):
    return b"$%s#%02x" % (data, sum(data) & 0xFF)


class Debugger:
    """The few words of GDB's remote protocol that the tests need."""

    def __init__(self, port):
        for _ in range(100):
            try:
                self.socket = socket.create_connection(("127.0.0.1", port), 10)
                break
            except ConnectionRefusedError:
                time.sleep(0.05)
        self.received = b""

    def reply(self):
        """The data of the next packet, or None when the connection has ended."""
        while True:
            start = self.received.find(b"$")
            end = self.received.find(b"#", start)
            if 0 <= start < end <= len(self.received) - 3:
                data = self.received[start + 1:end]
                self.received = self.received[end + 3:]
                self.socket.sendall(b"+")
                return data.decode()
            try:
                part = self.socket.recv(65536)
            except ConnectionResetError:
                part = b""
            if not part:
                return None
            self.received += part

    def ask(self, text):
        self.socket.sendall(packet(text if isinstance(text, bytes) else text.encode()))
        return self.reply()

    def register(self, number):
        return struct.unpack("<Q", bytes.fromhex(self.ask("p%x" % number)))[0]


class SimulatorTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.program = os.path.join(folder.name, "program.elf")

    def command(self, words, *options):
        Path(self.program).write_bytes(elf(words))
        return [_simulator, "--no-stats", "--memory", "1", *options, self.program]

    def run_guest(self, words, *options, **kwargs):
        kwargs.setdefault("stdin", subprocess.DEVNULL)
        return subprocess.run(self.command(words, *options), stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                              timeout=20, **kwargs)

    # End of the program and console output through tohost

    def test_32_bit_store_to_tohost_ends_the_program(self):
        loop = [addi(A0, ZERO, 1), sw(A0, S2, 0)]
        for name, tail in (("jumps to itself", [jump(0)]),
                           ("stores again and again", [jump(-4)]),
                           ("writes the upper half", [sw(ZERO, S2, 4), jump(-8)]),
                           ("waits for an interrupt", [WFI, jump(-4)])):
            with self.subTest(name):
                self.assertEqual(self.run_guest(SETUP + loop + tail).returncode, 0)

    def test_tohost_written_in_two_halves_is_one_command(self):
        # 'a' is odd: taken alone, the lower half would look like an exit code.
        halves = [addi(T1, ZERO, ord("a")), lui(T2, 0x01010)]
        for name, stores in (("lower first", [sw(T1, S2, 0), sw(T2, S2, 4)]),
                             ("upper first", [sw(T2, S2, 4), sw(T1, S2, 0)])):
            with self.subTest(name):
                wait = [ld(A1, S2, 0x40), branch(0, A1, ZERO, -4)]
                result = self.run_guest(SETUP + halves + stores + wait + [addi(A0, ZERO, 0)] + EXIT)
                self.assertEqual((result.returncode, result.stdout), (0, b"a"))

    # Memory around the RAM

    def test_segment_that_starts_below_the_ram(self):
        words = SETUP + [addi(A0, ZERO, 0)] + EXIT
        self.assertEqual(self.run_guest(words, "--ram-base", hex(TOHOST)).returncode, 0)

    def test_access_just_below_the_ram_is_kept_apart(self):
        words = SETUP + [ld(A0, S1, -8), branch(1, A0, ZERO, 16), sd(S1, S1, -8), ld(A0, S1, -8),
                         xor(A0, A0, S1)] + EXIT
        self.assertEqual(self.run_guest(words).returncode, 0)

    # Standard input and output

    def test_stdin_stays_blocking(self):
        read_end, write_end = os.pipe()
        self.addCleanup(os.close, read_end)
        self.addCleanup(os.close, write_end)
        missing = [_simulator, "--memory", "1", self.program + ".missing"]
        endless = self.command(SETUP + [jump(0)], "--max-insns", "100")
        for command in (missing, endless):
            result = subprocess.run(command, stdin=read_end, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                    timeout=20)
            self.assertEqual(result.returncode, 1)
            self.assertFalse(fcntl.fcntl(read_end, fcntl.F_GETFL) & os.O_NONBLOCK)

    def test_console_input_does_not_wait(self):
        read_end, write_end = os.pipe()
        self.addCleanup(os.close, read_end)
        self.addCleanup(os.close, write_end)
        # The exit code tells whether a character came: the answer is 0x0100...00 | character.
        words = SETUP + console(0) + [slli(A0, A1, 8), branch(0, A0, ZERO, 8), addi(A0, ZERO, 1)] + EXIT
        self.assertEqual(self.run_guest(words, stdin=read_end).returncode, 0)
        os.write(write_end, b"x")
        self.assertEqual(self.run_guest(words, stdin=read_end).returncode, 1)

    def test_no_output_is_lost_on_a_terminal(self):
        count = 4 * 4096
        words = (SETUP + [lui(T1, count >> 12)] + console(1, ord("x"))
                 + [addi(T1, T1, -1), branch(1, T1, ZERO, -32), addi(A0, ZERO, 0)] + EXIT)
        master, terminal = pty.openpty()
        process = subprocess.Popen(self.command(words), stdin=terminal, stdout=terminal, stderr=subprocess.DEVNULL)
        os.close(terminal)
        received = 0
        try:
            time.sleep(0.3)  # let the guest fill the terminal's buffer
            while True:
                try:
                    data = os.read(master, 1024)
                except OSError:  # Linux reports the end this way
                    break
                if not data:
                    break
                received += data.count(b"x")
            self.assertEqual(process.wait(10), 0)
        finally:
            process.kill()
            process.wait()
            os.close(master)
        self.assertEqual(received, count)

    def test_system_call_with_a_bad_pointer(self):
        here = -100  # AT_FDCWD
        for name, call in (("write", (64, 1, 0, 4)), ("write, length -1", (64, 1, 0, -1)), ("read", (63, 0, 0, 4)),
                           ("pwrite", (68, 1, 0, 4, 0)), ("pread", (67, 0, 0, 4, 0)), ("openat", (56, here, 0, 4, 0, 0)),
                           ("fstat", (80, 0, 0)), ("fstatat", (79, here, 0, 4, 0, 0)), ("faccessat", (48, here, 0, 4, 0)),
                           ("chdir", (49, 0)), ("getcwd", (17, 0, 2047))):
            with self.subTest(name):
                words = SETUP + syscall(*call) + [addi(A0, A1, 14), branch(0, A0, ZERO, 8), addi(A0, ZERO, 1)]  # EFAULT
                words += [slli(S1, A0, 0)] + console(1, ord("x")) + [addi(A0, S1, 0)] + EXIT
                with open(__file__, "rb") as source:
                    result = self.run_guest(words, stdin=source)
                self.assertEqual((result.returncode, result.stdout, result.stderr), (0, b"x", b""))

    def test_system_call_with_a_good_pointer(self):
        words = SETUP + [addi(T0, ZERO, ord("k")), sd(T0, S2, 0x100), addi(A0, S2, 0x100)]
        call = syscall(64, 1, 0, 1)
        call[5] = addi(T0, A0, 0)  # the address instead of a number
        words += call + [addi(A0, A1, -1)] + EXIT
        result = self.run_guest(words)
        self.assertEqual((result.returncode, result.stdout), (0, b"k"))

    # GDB

    def debug(self, words, *options, address=""):
        """Start the program under a debugger; returns the process and the debugger."""
        with socket.socket() as probe:
            probe.bind(("127.0.0.1", 0))
            port = probe.getsockname()[1]
        process = subprocess.Popen(self.command(words, "--gdb", address + str(port), *options),
                                   stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        self.addCleanup(process.wait)
        self.addCleanup(process.kill)
        debugger = Debugger(port)
        self.addCleanup(debugger.socket.close)
        return process, debugger

    def test_gdb_reads_and_writes_at_null(self):
        _, gdb = self.debug(SETUP + [jump(0)])
        self.assertEqual(gdb.ask("m0,4"), "E14")
        self.assertEqual(gdb.ask("M0,1:00"), "E14")
        self.assertEqual(gdb.ask("m80000000,4"), struct.pack("<I", SETUP[0]).hex())

    def test_gdb_program_stands_still_until_it_is_continued(self):
        _, gdb = self.debug(SETUP + [jump(0)])
        self.assertEqual([gdb.register(PC) for _ in range(5)], [BASE] * 5)

    def test_gdb_step_breakpoint_and_exit(self):
        loop = BASE + 4 * len(SETUP) + 4
        words = SETUP + [addi(A1, ZERO, 3), addi(A1, A1, -1), branch(1, A1, ZERO, -4), addi(A0, ZERO, 7)] + EXIT
        process, gdb = self.debug(words)
        for count in (1, 2):
            self.assertEqual(gdb.ask("s"), "T05thread:1;")
            self.assertEqual(gdb.register(PC), BASE + 4 * count)
        self.assertEqual(gdb.ask("Z0,%x,4" % loop), "OK")
        for left in (3, 2, 1):
            self.assertEqual(gdb.ask("c"), "T05thread:1;swbreak:;")
            self.assertEqual((gdb.register(PC), gdb.register(A1)), (loop, left))
            self.assertEqual(gdb.ask("vCont;s:1"), "T05thread:1;")
        self.assertEqual(gdb.ask("z0,%x,4" % loop), "OK")
        self.assertEqual(gdb.ask("c"), "W07")
        self.assertEqual(process.wait(10), 1)

    def test_gdb_ctrl_c(self):
        _, gdb = self.debug(SETUP + [jump(0)])
        for _ in range(2):
            gdb.socket.sendall(packet(b"c") + b"+")
            time.sleep(0.1)
            gdb.socket.sendall(b"\x03")
            self.assertEqual(gdb.reply(), "T02thread:1;")
            self.assertEqual(gdb.register(PC), BASE + 4 * len(SETUP))

    def test_gdb_watchpoints(self):
        words = SETUP + [ld(A0, S2, 0x100), sd(S1, S2, 0x108), sd(S1, S2, 0x100), jump(0)]
        first = BASE + 4 * len(SETUP)
        for kind, stops in ((2, [first + 12]), (3, [first + 4]), (4, [first + 4, first + 12])):
            with self.subTest(kind):
                _, gdb = self.debug(words)
                self.assertEqual(gdb.ask("Z%d,%x,8" % (kind, TOHOST + 0x100)), "OK")
                for stop in stops:
                    self.assertEqual(gdb.ask("c"), "T05thread:1;watch:%016x;" % (TOHOST + 0x100))
                    self.assertEqual(gdb.register(PC), stop)

    def test_gdb_breakpoints_are_freed(self):
        _, gdb = self.debug(SETUP + [jump(0)])
        for address in range(BASE, BASE + 400, 4):
            self.assertEqual(gdb.ask("Z0,%x,4" % address), "OK")
            self.assertEqual(gdb.ask("z0,%x,4" % address), "OK")

    def test_gdb_ebreak_in_the_program(self):
        words = SETUP + set_mtvec(7) + [EBREAK, addi(A0, ZERO, 0)] + EXIT
        _, gdb = self.debug(words)
        self.assertEqual(gdb.ask("c"), "T05thread:1;")
        self.assertEqual(gdb.register(PC), BASE + 4 * 7)
        self.assertEqual(gdb.ask("c"), "W00")

    def test_gdb_step_does_not_wait_or_leave_the_code(self):
        # A timer interrupt is due all the time, and the handler is at BASE.
        words = SETUP + set_mtvec(0) + set_timer(0, 8) + [WFI, addi(A1, ZERO, 1), jump(0)]
        _, gdb = self.debug(words)
        for count in range(1, len(words)):
            self.assertEqual(gdb.ask("s"), "T05thread:1;")
            self.assertEqual(gdb.register(PC), BASE + 4 * count)

    def test_gdb_two_harts(self):
        # Hart 0 waits for hart 1 to write a flag, hart 1 for the debugger.
        words = SETUP + [csrr(A0, 0xF14), branch(1, A0, ZERO, 16), ld(A1, S2, 0x100), branch(0, A1, ZERO, -4),
                         jump(0), ld(A1, S2, 0x108), branch(0, A1, ZERO, -4), sd(S1, S2, 0x100), jump(0)]
        after_flag = BASE + 4 * len(SETUP) + 16
        _, gdb = self.debug(words, "--cores", "2")
        self.assertEqual(gdb.ask("vCont?"), "vCont;c;C;s;S")
        self.assertEqual((gdb.ask("Hg0"), gdb.ask("qC")), ("OK", "QC1"))
        self.assertEqual(gdb.ask("Z0,%x,4" % (BASE + 4 * len(SETUP) + 20)), "OK")
        self.assertEqual(gdb.ask("c"), "T05thread:2;swbreak:;")
        self.assertEqual((gdb.register(A0), gdb.ask("qC")), (1, "QC2"))  # hart 1 is selected
        self.assertEqual((gdb.ask("Hg0"), gdb.register(A0)), ("OK", 1))
        self.assertEqual(gdb.ask("z0,%x,4" % (BASE + 4 * len(SETUP) + 20)), "OK")
        # Only the named hart moves.
        self.assertEqual(gdb.ask("Hg1"), "OK")
        before = gdb.register(PC)
        self.assertEqual(gdb.ask("vCont;s:2"), "T05thread:2;")
        self.assertEqual((gdb.ask("Hg1"), gdb.register(PC)), ("OK", before))
        # Stepping hart 0 lets hart 1 go on, so that the wait ends.
        self.assertEqual(gdb.ask("M%x,1:01" % (TOHOST + 0x108)), "OK")
        for _ in range(20):
            self.assertEqual(gdb.ask("vCont;s:1;c"), "T05thread:1;")
        self.assertEqual(gdb.register(PC), after_flag)

    def test_gdb_large_blocks_of_memory(self):
        process, gdb = self.debug(SETUP + [jump(0)])
        size = int(gdb.ask("qSupported").split(";")[0].split("=")[1], 16)
        data = bytes(range(256)) * 16
        target = TOHOST + 0x1000
        # What GDB's load command does: binary, as much as fits into a packet
        at = 0
        while at < len(data):
            block = b""
            count = 0
            while at + count < len(data) and len(block) < size - 40:
                byte = data[at + count:at + count + 1]
                block += b"}" + bytes([byte[0] ^ 0x20]) if byte in b"#$}*" else byte
                count += 1
            self.assertEqual(gdb.ask(b"X%x,%x:" % (target + at, count) + block), "OK")
            at += count
        read = b""
        while len(read) < len(data):
            answer = gdb.ask("m%x,%x" % (target + len(read), len(data) - len(read)))
            self.assertEqual(len(answer) // 2, min(size // 2, len(data) - len(read)))
            read += bytes.fromhex(answer)
        self.assertEqual(read, data)
        # More than was announced is an error, not the end
        self.assertEqual(gdb.ask("M%x,1000:%s" % (target, "5a" * 4096)), "E02")
        self.assertIsNone(process.poll())

    def test_gdb_repeats_a_damaged_packet(self):
        _, gdb = self.debug(SETUP + [jump(0)])
        gdb.socket.sendall(b"$p20#00")
        self.assertEqual(gdb.socket.recv(1), b"-")
        self.assertEqual(gdb.register(PC), BASE)

    def test_gdb_listens_on_this_computer_only(self):
        _, gdb = self.debug(SETUP + [jump(0)], address="0.0.0.0:")
        self.assertEqual(gdb.register(PC), BASE)
        result = self.run_guest(SETUP + [jump(0)], "--gdb", "nowhere:1234")
        self.assertIn(b"nowhere", result.stderr)
        if sys.platform.startswith("linux"):  # all of 127.x.x.x is there
            _, gdb = self.debug(SETUP + [jump(0)])
            port = gdb.socket.getpeername()[1]
            with self.assertRaises(ConnectionRefusedError):
                socket.create_connection(("127.0.0.2", port), 10)

    # Instructions, traps and interrupts

    def test_wfi_ends_with_interrupts_off(self):
        words = SETUP + set_timer(1000, 0) + [WFI, addi(A0, ZERO, 0)] + EXIT
        self.assertEqual(self.run_guest(words).returncode, 0)

    def test_vectored_traps(self):
        start = SETUP + set_mtvec(16, 1)
        fail = [addi(A0, ZERO, 1)] + EXIT
        succeed = [addi(A0, ZERO, 0)] + EXIT
        # An exception goes to the base, the timer interrupt (7) to entry 7.
        for name, cause, entry in (("exception", [EBREAK], 0), ("timer", set_timer(100, 8) + [jump(0)], 7)):
            with self.subTest(name):
                words = start + cause
                words += [EBREAK] * (16 - len(words))
                table = [jump(4 * (8 - at + (0 if at == entry else len(succeed)))) for at in range(8)]
                self.assertEqual(self.run_guest(words + table + succeed + fail).returncode, 0)

    def test_zeros_are_an_illegal_instruction(self):
        words = SETUP + set_mtvec(11) + [0] + [addi(A0, ZERO, 1)] + EXIT[:3]
        words += [csrr(A0, 0x342), addi(A0, A0, -2)] + EXIT  # mcause 2
        self.assertEqual(len(SETUP) + 7, 11)
        self.assertEqual(self.run_guest(words).returncode, 0)

    def test_lr_sc_of_two_harts(self):
        counter, done = 0x100, 0x140
        words = SETUP + [addi(A0, S2, counter), addi(T2, ZERO, 1000),
                         atomic(2, A1, A0, 0), addi(A1, A1, 1), atomic(3, T0, A0, A1), branch(1, T0, ZERO, -12),
                         addi(T2, T2, -1), branch(1, T2, ZERO, -20),
                         addi(A1, S2, done), addi(T0, ZERO, 1), atomic(0, ZERO, A1, T0),
                         csrr(T0, 0xF14), branch(0, T0, ZERO, 8), jump(0),
                         addi(T1, ZERO, 2), ld(T0, A1, 0), branch(1, T0, T1, -4),
                         ld(A0, S2, counter), addi(A0, A0, -2000)] + EXIT
        self.assertEqual(self.run_guest(words, "--cores", "2").returncode, 0)

    def test_smallest_word_divided_by_minus_one(self):
        words = SETUP + [lui(T1, 0x80000), addi(T2, ZERO, -1), muldiv_word(4, A0, T1, T2), xor(A0, A0, T1),
                         muldiv_word(6, A1, T1, T2), add(A0, A0, A1)] + EXIT
        result = self.run_guest(words)
        self.assertEqual((result.returncode, result.stderr), (0, b""))  # nothing from the sanitizer

    def test_trace_of_atomics_and_c_lui(self):
        words = SETUP + [addi(A1, S2, 0x100), atomic(3, A0, A1, 0), atomic(1, A0, A1, 0), atomic(0, A0, A1, 0, 1),
                         atomic(2, A0, A1, 0, 3), 0x657D757D, addi(A0, ZERO, 0)] + EXIT
        trace = self.run_guest(words, "--trace").stderr.decode()
        for text in ("sc.d a0", "amoswap.d a0", "amoadd.d.rl a0", "lr.d.aqrl a0", "c.lui a0,0xfffff\n", "c.lui a0,0x1f\n"):
            with self.subTest(text):
                self.assertIn("; " + text, trace)


if __name__ == "__main__":
    unittest.main()
