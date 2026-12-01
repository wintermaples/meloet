# RLIMIT_RTTIME and rtkit, for real-time worker threads (2026-12-02)

Asked before building multi-core track rendering (B-105; plan in `target/r14-shared/multicore-plan.md`). Done by the research helper; sources at the end with their confidence.

## Findings

1. **Counted per thread, limit shared by the process** (A). The kernel keeps `rt.timeout` in each thread's `sched_rt_entity`; the limit is in the process's `signal` struct. The man page says "process"; the kernel source counts per thread.
2. **What counts** (A): only SCHED_FIFO/RR tasks; +1 every scheduler tick while running, without blocking.
3. **Reset only by really sleeping and being woken** (A): `enqueue_task_rt()` with `ENQUEUE_WAKEUP` sets it to 0. A poll/epoll/futex that returns at once (the wake-up is already there), `sched_yield` and being preempted do not reset it.
4. **Soft → SIGXCPU, hard → SIGKILL** (A). The hard limit is checked first; past the soft limit the soft value grows by 1 s, so SIGXCPU repeats about every second. With soft = hard there is no SIGXCPU, only SIGKILL.
5. **SIGXCPU goes to the whole process** (A, `PIDTYPE_TGID`); its default action is Core. Without a handler one runaway thread ends the process.
6. **rtkit does not set RLIMIT_RTTIME** (A); it reads the hard column of `/proc/<pid>/limits` and refuses (`-EPERM`) unless it is ≤ `rttime_usec_max` (default 200 000 µs). "unlimited" is refused.
7. **With RLIMIT_RTPRIO and `sched_setscheduler` directly, RLIMIT_RTTIME stays unlimited** unless someone sets it (A for the defaults: RTTIME infinite, RTPRIO 0; the rest is inference).
8. **An overloaded callback that really sleeps each period never reaches the limit** (C, inference from 3). Danger: a callback longer than its period whose next wake-up is already queued, so the wait returns at once, for more than 200 ms of CPU in a row.

## meloet now (`crates/meloet-engine/src/priority.rs`)

- SCHED_FIFO with `SCHED_RESET_ON_FORK`, priority 20.
- `by_limit` (direct, when RLIMIT_RTPRIO ≥ 1) does not set RLIMIT_RTTIME: unlimited on this PC.
- `by_rtkit` sets soft and hard both to `min(current, RTTimeUSecMax)` = 200 ms, so going over is SIGKILL with no warning, for the whole process. Every real-time thread of the process lives under it. No SIGXCPU handler.

## rtkit limits (0.13/0.14 defaults, A)

| Option | Default | Over it |
|---|---|---|
| `--max-realtime-priority` | 20 | `-EPERM` |
| `--rttime-usec-max` | 200 000 µs | `-EPERM` if the hard RTTIME is larger or unlimited |
| `--threads-per-user-max` | 25 | `-EBUSY` (D-Bus AccessDenied) |
| `--processes-per-user-max` | 15 | `-EBUSY` |
| `--actions-burst-sec` / `--actions-per-burst-max` | 20 s / 25 | `-EBUSY`, syslog warning |
| canary | cheep 5 s, watchdog 10 s, refuse 5 min | demotes RT threads to SCHED_OTHER and refuses new ones for 5 minutes |

Counted per user over all their processes (meloet, plugin hosts, PipeWire clients, browsers). `MakeThreadRealtime` and `MakeThreadHighPriority` both count toward the burst limit. A demotion by the canary is silent.

## PipeWire and JACK

- PipeWire `module-rt`: `rt.time.soft`/`hard` default -1; through rtkit it cuts the soft limit to `RTTimeUSecMax` (hard not checked); direct RLIMIT_RTPRIO path sets nothing; no SIGXCPU handler (A).
- JACK2 `JackPosixThread.cpp`: SCHED_FIFO, retry with `SCHED_RESET_ON_FORK`; nothing about RTTIME in that file (A).

## What this means for the multi-core plan (lead, C)

- Workers must really sleep (futex wait that blocks) at least once per block when idle; a spin-only wait never resets the counter.
- Through rtkit: set soft below hard (e.g. 100 / 200 ms; rtkit only checks hard) and add an async-signal-safe SIGXCPU handler that drops the workers to normal priority (and logs) before the hard limit.
- Ask rtkit for the workers one at a time and stay well under 25 threads per user and 25 requests per 20 s, counting plugin hosts.
- To check by measuring: whether cpal's PipeWire thread returns from its wait without sleeping when the callback overruns (`strace -f -T`, `/proc/<tid>/schedstat`).

## Sources

| Rank | Source | What |
|---|---|---|
| A | https://man7.org/linux/man-pages/man2/getrlimit.2.html | RLIMIT_RTTIME, SIGXCPU/SIGKILL, reset by blocking calls |
| A | https://raw.githubusercontent.com/torvalds/linux/master/kernel/time/posix-cpu-timers.c | `check_thread_timers`, `check_rlimit` |
| A | https://raw.githubusercontent.com/torvalds/linux/master/kernel/sched/rt.c | `watchdog()`, `enqueue_task_rt` reset |
| A | https://raw.githubusercontent.com/torvalds/linux/master/include/asm-generic/resource.h | defaults |
| A | https://man7.org/linux/man-pages/man7/signal.7.html | SIGXCPU default action |
| A | https://raw.githubusercontent.com/heftig/rtkit/master/rtkit-daemon.c, https://sources.debian.org/data/main/r/rtkit/0.14-1/rtkit-daemon.c | rtkit defaults and checks |
| A | https://raw.githubusercontent.com/heftig/rtkit/master/README | rtkit design |
| A | https://raw.githubusercontent.com/pipewire/pipewire/master/src/modules/module-rt.c, https://docs.pipewire.org/page_module_rt.html | PipeWire RT |
| A | https://raw.githubusercontent.com/jackaudio/jack2/master/posix/JackPosixThread.cpp | JACK2 |
| B | https://tracker.debian.org/pkg/rtkit | rtkit 0.14 exists |
| C | the "means for the plan" part | inference |

The research tool put a small model's summary between the pages and the helper, so quoted code may not be word for word; the numbers and behaviour agreed across sources.
