# Rewindiam integration build — P100 / GP100 (2026-12-22)

This branch (`p100/integration-20261221`) is a **personal integration build** in the
`Rewindiam/nvdriver` fork. It combines open community PRs for the GP100/Tesla P100 with our
P100 work (PMU clock plan, per-card tables, P13 board power, NVML ECC/clocks/persistence,
EGL/OpenGL context support, tests) on top of the verified `p100/master` tree. It is **not**
affiliated with or endorsed by the upstream `nvdriver` project. License and copyright
notices of the original project are preserved (MIT; see `LICENSE`, `NOTICE.txt`, `licenses/`).

## Base

- `p100/master` `43370c6b` = `origin/master` `7649b91c` merged into `p100/master`
  (includes the GP100/P100 bring-up lineage from PR #1792 / `gp100-int15`, per-card PMU tables
  from PR #4, and the PMU plan / HBM work validated on 2x Tesla P100-PCIE-16GB).

## Included in this branch

| Commit | What | Author / PR |
|---|---|---|
| `81a102b8` | `gp100_pmu_ladder` defaults to 1 (recorded per-card tables are opt-in) | Rewindiam, PR #5 |
| `92d59b5d` | Merge P13 LS PMU I2C board power: 7 commits from PR #2034 (GP104/Pascal INA3221 over LS PMU I2C RPC) + GP100 build fixes `8f0a9ec0` + GP100 port `6dc4c374`, `367c2dbe` | Rewindiam + forkymcforkface (PR #2034) |
| `7d635602` | Merge D2 tests: 9 tests for PMU plan replay/ladder/image parsing/defaults | Rewindiam (`4bd599b6`) |
| `145777e5` | `tools/gp100_pmu/`: capture per-card PMU data, build replay and ladder tables | Rewindiam, PR #6 (`434a55e5`) |
| `32bb0c00` | Adapt default test to `gp100_pmu_ladder=1`, apply rustfmt | Rewindiam |
| `ee2aacf7` | P0-1: accept VASPACE_SIZE device default space for `0x801806` (GLES EGL contexts on P100) | Rewindiam |
| `57909cd2` | NVML `clocks.max.memory` follows a tuned HBM2 clock (837 MHz when ndiv=62) | Rewindiam |
| `7bb22d85` | GP100 NVML ECC blocks as stock 580.178.04 (zeros, headers); persistence admin from the RM file opener (`file_ns_capable(CAP_SYS_ADMIN)`) | Rewindiam |
| `a99af62b` | P0-2: map pre-GSP explicit VASpace through the native default directory (`native_default_root`); GL/default + GLES es2/es3 EGL contexts | Rewindiam |
| `c0e635f5` | Refresh `reports/kernel-module-codegen-validation.json` for the integrated KO | Rewindiam |

## Deliberately not included

- `gp100.fw` and `gp100-replay-*.bin` (per-card replay images), VBIOS dumps and any other
  NVIDIA-derived binaries — extract/build them locally, do not redistribute.
- `gp100_pmgr` (PMGR power-monitor path): on our P100 it halts the PMU after `PMGR_LOAD`
  (latch 0x3 / phase 15) — not enabled; board power is provided by P13 (`gp100_pmu_i2c`).
- Credentials, server paths, personal logs.

## Options and defaults

- `gp100_pmu_ladder=1` (default): recorded per-card tables (ladders, built-in plan, outer
  limits) are **withheld**; set `gp100_pmu_ladder=0` to opt in on cards for which the recorded
  tables match (BDF + VBIOS). Our 2x P100 run with `gp100_pmu_ladder=0`.
- `gp100_pmu_i2c=0` (default): opt-in board power over LS PMU I2C RPC. Requires the card's
  built-in clock plan (`gp100_pmu_rtos=4`, Stock plan). On our P100 (VBIOS 86.00.41.00.06)
  the VBIOS layout selects port 2, INA3221 addresses 0x40/0x41, inputs 0/2, offset 400 mA.
  Confirmed on hardware; the poller stops itself on timeout/bus error/transport failure and
  after 3 NACK/bad ID.
- `p100_hbm_ndiv=0` (default = stock 715.5 MHz); `62` (837 MHz HBM2) was tested and is kept
  for the stability margin and +21% D2D copy on our cards.
- P2P on P100: with the default translated IOMMU `pcie_p2p_allowed_pair` stays false
  (`CanAccessPeer=0`). Boot with `iommu=pt` (Passthrough) on the kernel command line:
  `cuDeviceCanAccessPeer=1`, `cuCtxEnablePeerAccess=0`, peer copy **10.24 GB/s** both ways on
  our 2x P100 (stock driver in the same window: 0.2 GB/s), no code option required.
- Persistence: `nvidia-persistenced` service is run as `nvdrv-persistenced.service` without
  `--no-persistence-mode` to start with persistence enabled (matches stock default);
  `nvidia-smi -pm 0/1` works in both directions.

## Verification on 2x Tesla P100-PCIE-16GB (kernel 7.0.0-48-generic)

Build (integration `c0e635f5`, KO sha256 `8d855ee1…`): `make modules` passed (`passed: true`,
largest_stack 1016/1024); `cargo fmt --all -- --check` clean;
`cargo test -p nv-rs-core --lib`: **4033 passed, 0 failed, 174 ignored**.

On-silicon:

- PMU plan / HBM: plan holds (HUB_ON `87100003`, guard 000c96a8, held=2), HBM2 837 MHz
  (`p100_hbm_ndiv=62`); board power via P13 LS PMU I2C: idle **55.6–57.0 W**, load max
  **101–158 W** (limit 250 W), `hwmon power1_average` matches.
- NVML: power.draw follows I2C board power; `clocks.max.memory` 837; ECC query
  `0,0,0,0,0` on both cards (stock: GPU0 ECC disabled/N/A, GPU1 aggregate 33/102 — aggregate
  counters remain recorded zeros; `nvidia-smi -q -d ECC` shows 0s, L1/CBU N/A);
  persistence enabled at boot, `-pm 0/1` works.
- 3D/EGL: `s-egl-probe-20261221.py all` **passed=6** — GL/default + GLES es2/es3 contexts
  makeCurrent on both P100 (same set as stock 580.196.07; explicit GL 4.5/3.3 attributes in
  the probe return 0x3004 on stock too). GLES render: ES3.0 clear/readback OK; `glDrawArrays`
  still SIGSEGV in libnvidia-eglcore (open item P0-3).
- CUDA/API/LLM (same-window comparison vs stock 580.196.07): cuda_microbench launch 4.31–4.36 µs
  (stock 4.31), FMA 8566–8568 GFLOPS (stock 8564), D2D 322 GB/s (stock 266), cuBLAS 5176–5216
  (stock 5273), cuFFT 1427–1430/678–693/615–617 (stock 1331/622/576), cuRAND 80/84/37 (stock
  81/85/37), OpenCL 64/64, API OK=17 (4.36 vs 4.39 µs), LLM bench N=5 **75.1–75.5 tok/s**
  (stock 71.8–72.8). Soak: 65 requests under iommu=pt med **72.29** (err 0); long soak 72.95
  (2439 requests, err 0); Xid/AER 0.
- Acceptance: **22 PASS / 0 FAIL / 0 WARN**; `e1_cuda_probe --single/--p2p` OK; P2P 10.24 GB/s.

## Build / install / rollback

```
make modules && make uvm-bridge && make modeset-bridge
# options: ... gp100_pmu_rtos=4 gp100_pmu_step=15 gp100_pmu_perf=1 gp100_pmu_hub=1 gp100_pmu_plan_top=0
#          p100_hbm_ndiv=62 gp100_pmu_i2c=1 gp100_pmu_ladder=0
# P2P: add iommu=pt to GRUB_CMDLINE_LINUX_DEFAULT and update-grub
```

Rollback: restore the previous `nvidia_rs.ko` and `/etc/modprobe.d/nvdriver.conf` from a
backup and reload (or reboot). For `gp100_pmu_i2c`, clearing the option returns to the
previous behaviour (power telemetry N/A). For P2P, remove `iommu=pt` and update-grub.

## Attribution

Thank you to the authors of the included open PRs: **blackttc55** (gp100-int15 / PR #1792
lineage), **4claps** (per-card PMU tables / PR #4), **forkymcforkface** (PR #2034,
Pascal INA3221 over LS PMU I2C). Original project: `nvdriver/nvdriver` (MIT, QuixiAI /
Eric Hartford). This fork build is maintained by Rewindiam.
