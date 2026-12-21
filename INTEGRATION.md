# Rewindiam integration build — P100 / GP100 (2026-12-21)

This branch (`p100/integration-20261221`) is a **personal integration build** in the
`Rewindiam/nvdriver` fork. It combines open community PRs for the GP100/Tesla P100 with our
P100 work (PMU clock plan, per-card tables, P13 board power, tests) on top of the verified
`p100/master` tree. It is **not** affiliated with or endorsed by the upstream `nvdriver`
project. License and copyright notices of the original project are preserved (MIT; see
`LICENSE`, `NOTICE.txt`, `licenses/`).

## Base

- `p100/master` `43370c6b` = `origin/master` `7649b91c` merged into `p100/master`
  (includes the GP100/P100 bring-up lineage from PR #1792 / `gp100-int15`, per-card PMU tables
  from PR #4, and the PMU plan / HBM work validated on 2x Tesla P100-PCIE-16GB).

## Included in this branch

| Commit | What | Author / PR |
|---|---|---|
| `81a102b8` | `gp100_pmu_ladder` defaults to 1 (recorded per-card tables are opt-in) | Rewindiam, PR #5 |
| `92d59b5d` | Merge P13 LS PMU I2C board power: 7 commits from PR #2034 (GP104/Pascal INA3221 over LS PMU I2C RPC) + GP100 build fixes `8f0a9ec0` + GP100 port `6dc4c374`, `367c2dbe` (real PMU RTOS FBQ session, `gp100_pmu_i2c=1`) | forkymcforkface (PR #2034), Rewindiam (P13) |
| `7d635602` | Merge D2 tests: 9 tests for PMU plan replay/ladder/image parsing/defaults | Rewindiam (`4bd599b6`) |
| `145777e5` | `tools/gp100_pmu/`: capture per-card PMU data, build replay and ladder tables | Rewindiam, PR #6 (`434a55e5`) |
| `32bb0c00` | Adapt default test to `gp100_pmu_ladder=1`, apply rustfmt | Rewindiam |

## Deliberately not included

- `gp100.fw` and `gp100-replay-*.bin` (per-card replay images), VBIOS dumps and any other
  NVIDIA-derived binaries — extract/build them locally, do not redistribute.
- `gp100_pmgr` (PMGR power-monitor path): on our P100 it halts the PMU after `PMGR_LOAD`
  (latch 0x3 / phase 15) — not enabled; board power is provided by P13 (`gp100_pmu_i2c`).
- Credentials, server paths, personal logs.

## Options and defaults

- `gp100_pmu_ladder=1` (default): recorded per-card tables (ladders, built-in plan, outer
  limits) are **withheld**; set `gp100_pmu_ladder=0` to opt in on cards for which the recorded
  tables match (BDF + VBIOS).
- `gp100_pmu_i2c=0` (default): opt-in board power over LS PMU I2C RPC. Requires the card's
  built-in clock plan (`gp100_pmu_rtos=4`, Stock plan). On our P100 (VBIOS 86.00.41.00.06)
  the VBIOS layout selects port 2, INA3221 addresses 0x40/0x41, inputs 0/2, offset 400 mA.
  The poller stops itself on timeout/bus error/transport failure and after 3 NACK/bad ID.
- `p100_hbm_ndiv=0` (default = stock 715.5 MHz); `62` (837 Mbps) was tested and is kept for
  the stability margin on our cards.

## Verification on 2x Tesla P100-PCIE-16GB (kernel 7.0.0-48-generic)

Build: `make modules` passed (`passed: true`, stack 1016); `cargo fmt --all -- --check` clean;
`cargo test -p nv-rs-core --lib`: **4030 passed, 0 failed, 174 ignored**.

On-silicon (KO built from P13 branch `367c2dbe`, `gp100_pmu_i2c=1`, Stock plan,
`p100_hbm_ndiv=62`):

- Board power (`nvidia-smi --query-gpu=power.draw`): idle **56.3 / 57.8 W**;
  bench load max **101.0 / 131.8 W**; 15-min soak sampler median **83.2 / 120.9 W**,
  max **118.8 / 157.5 W**; limit 250 W. `hwmon` `nvdriver` `power1_average` matches
  (e.g. 56.317 / 57.761 W idle). dmesg: “board power ... W from the LS PMU I2C RPC path”.
- Performance: bench N=3 median **76.3 tok/s** (+7.2% vs 71.2 baseline), TTFT 0.06 s.
- Stability: 7 h 40 min soak (PMU plan, ndiv=62, 6038 requests) median 72.46 tok/s, 0 errors;
  15-min P13 soak (200 requests) median 72.43 tok/s, 0 errors; Xid/AER 0.
- Acceptance: **22 PASS / 0 FAIL / 0 WARN**; `e1_cuda_probe --single`: PROBE OK (devices=2);
  SM 1328 MHz, MEM 837 MHz.

## Build / install / rollback

```
make modules && make uvm-bridge && make modeset-bridge
# options: ... gp100_pmu_rtos=4 gp100_pmu_step=15 gp100_pmu_perf=1 gp100_pmu_hub=1 gp100_pmu_plan_top=0
#          p100_hbm_ndiv=62 gp100_pmu_i2c=1 gp100_pmu_ladder=0
```

Rollback: restore the previous `nvidia_rs.ko` and `/etc/modprobe.d/nvdriver.conf` from a
backup and reload (or reboot). For `gp100_pmu_i2c`, clearing the option returns to the
previous behaviour (power telemetry N/A).

## Attribution

Thank you to the authors of the included open PRs: **blackttc55** (gp100-int15 / PR #1792
lineage), **4claps** (per-card PMU tables / PR #4), **forkymcforkface** (PR #2034,
Pascal INA3221 over LS PMU I2C). Original project: `nvdriver/nvdriver` (MIT, QuixiAI /
Eric Hartford). This fork build is maintained by Rewindiam.
