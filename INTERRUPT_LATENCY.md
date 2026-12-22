# Interrupt latency measurement

The optional RISC-V demo probe measures **timer deadline-to-handler-entry
latency** on single-core and SMP systems. It is not the ISR execution time,
task dispatch delay, or interval between kernel tick hooks.

## Run

With the RISC-V toolchain installed:

```sh
make CORES=1 IRQ_LATENCY=1 run
python3 tools/irq_latency.py tracedata/trace.btf

make CORES=2 IRQ_LATENCY=1 run
python3 tools/irq_latency.py tracedata/trace.btf

make CORES=8 IRQ_LATENCY=1 run
python3 tools/irq_latency.py tracedata/trace.btf
```

Save or rename each trace before the next run (the demo overwrites it).
`IRQ_LATENCY=0` is the default and does not change timer configuration. Builds
with the probe use separate `-irq1` output directories. The probe currently
requires RV64 and `TICKLESS=0`; it deliberately activates local measurement
timers on secondary harts, so it is inappropriate for comparing idle power
or tickless behavior.

On Core 0 the existing machine timer drives the FreeRTOS tick. On secondary
cores the probe enables an independent local machine timer at the same nominal
rate (1 kHz by default). Secondary timer interrupts return without incrementing
the kernel tick counter or requesting a scheduling switch. MSIP/IPI still uses
the existing scheduler path; its latency is not measured by this demo.

## Measurement model

1. The port programs the hart's CLINT `mtimecmp` (the request deadline);
   the timer interrupt becomes pending when shared `mtime` reaches it.
2. When the timer interrupt is handled, RV64 context is saved and the trap
   dispatcher identifies the machine timer cause.
3. The probe reads the low 32 bits of shared `mtime` and the hart's old
   `mtimecmp` before rearming the compare register. Those 32-bit samples
   match the width of `xGetCycles()`.
4. The normal timer re-arm completes before acquiring the trace lock.
5. Store one self-contained sample: the unsigned 32-bit difference
   `entry_ticks - request_ticks`. If the counter wrapped between the
   deadline and entry, that subtraction still yields the elapsed ticks.

The entry point is **after context save and interrupt classification**, not
the first instruction at the trap vector. The sample includes context-save
and capture overhead, any interrupt masking, scheduling/load effects, and
timer delivery delay. A compare already overdue when programmed measures
deadline lateness (including catch-up), not the physical time a pending line
has been asserted. The trace write is serialized; its delay is not included
in the stored duration, but instrumentation and extra probe interrupts can
perturb subsequent samples. The simulator uses a shared, fixed-rate mtime,
not a per-hart retired-instruction counter. Real boards need calibration
against a hardware timestamp or logic analyzer.

The sample is encoded in counter ticks, not quantized to the BTF time scale.
For the demo's 20 MHz timer, one tick is 50 ns. Convert using
`latency_ns = ticks * 1e9 / counter_frequency_hz`. Keep the raw tick count
and frequency together. Zero is valid. Unsigned 32-bit subtraction keeps a
counter wrap correct. A delta greater than 2³¹−1 ticks is rejected as an
inverted sample. At 20 MHz that bound is about 107 seconds, far above any
interrupt-latency sample of interest. Dropped samples are counted, and
`traceEND()` prints the total.

## Port to other targets

Call from an ISR that permits the FreeRTOS trace ISR lock:

```c
/* Capture the request time with hardware capture, a timer compare deadline,
 * or another explicitly identified trigger on the same counter. Capture entry
 * before any kernel or trace lock, then acknowledge/rearm the interrupt. */
btf_trace_interrupt_latency(irq_id, request_ticks, entry_ticks);
```

Both endpoints are 32-bit samples of the same counter. Compute nothing in
the port beyond capturing those two values; the recorder stores
`entry_ticks - request_ticks` with unsigned wrap. Use the servicing core ID,
captured by the logger. For repeated or nested interrupts, the port must
supply the **correct matching request** for each entry; this API does not
guess or pair requests from scheduling events. A
software timestamp before triggering is a software-trigger-to-handler metric,
not necessarily a physical assertion timestamp. For cross-core IRQs or IPI,
use a synchronized counter and an explicit request identity/coalescing policy.
Do not calculate cross-core deltas from unrelated per-core cycle counters.
High-priority interrupts that cannot use FromISR locks require a separate
safe capture buffer and deferred logging; do not call this API from them.

## Trace and analysis

Event ID 19 retains the existing 16-byte v1.4 record layout. Event timestamp
is the **trace-write** time (sample marker), `param1` is a 32-bit IRQ identity,
and `param2` is elapsed counter ticks. The core ID is the servicing hart.
The live exporter and offline converter emit the same STI note:

```text
1050,Core_1,0,STI,interrupt_latency,0,trigger,irq:7 ticks:3 hz:20000000
```

This is an illustrative 150 ns sample, not a benchmark result. BTFViewer
can display the STI marker in the trace. It is not an exact entry marker;
do not subtract the sample from the marker timestamp to locate the request.
`tools/irq_latency.py` reports Count, Min, Avg, p50, p95, p99, Max and Jitter
(Max−Min) in ns for each servicing core/IRQ. It preserves zero-duration samples and supports
plain BTF, gzip and bzip2 files. It warns of incomplete captures, malformed
rows and small percentile samples; captures with no samples are unavailable,
not zero-latency. A maximum is an observed maximum, not a guaranteed bound.

Use the updated gentrace for captures containing event 19: older converters
may reject unknown events. Existing traces remain readable by the new tool;
no header/record-size change is needed. VCD export continues to work but
does not represent interrupt latency payloads.

BTFViewer Desktop and Web show an **Interrupt Latency** Statistics section
with Count, Min, Avg, p50, p95, p99, Max, and Jitter for each servicing
core and IRQ; click a row for the histogram. Analysis Findings summarize the
worst core/IRQ, and the AI Assistant reads the same samples through
`query_raw_metric` with metric `interrupt_latency` (task `*`).
`analyze_distribution` does not accept interrupt latency. The bare metric
name `latency` is rejected by both tools, because it previously meant
off-CPU blocking. The Desktop CLI can plot one core/IRQ:

```sh
python BTFViewer/builds/btf_viewer.py snapshot tracedata/trace.btf -o irq.svg \
    --view plot --metric irq_latency --core Core_0 --irq 7
```

Heat maps, IPI request correlation, and hardware validation remain
follow-up work.

## Host tests

```sh
make -C tools test-irq-latency
```

This tests the native converter, a mocked trace recorder in 1-, 2- and 8-core
configurations, live/offline sample parity, 128-core ID encoding, 32-bit
timestamp rollover, 32-bit latency wrap, inverted durations, ring overflow,
zero durations, old traces and sub-microsecond precision. It does not test RISC-V interrupt
delivery or FreeRTOS SMP lock contention. On a real or simulated target, also verify
that all enabled cores produce samples, Core 0 alone advances kernel ticks,
and changing the workload/interrupt mask changes the latency distribution.
