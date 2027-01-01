# Natural spawning and the level random stream

Natural-spawn attempts stay on the server thread in the shuffled candidate order. Vanilla uses one level random stream for thunder rolls, spawn positions, pack attempts, and finalization, so moving those attempts to independent per-chunk streams changes both spawned mobs and later level random state.

When `HORIZON_PARALLEL_TICK` is on, the pass has at least two lanes, and there are at least 128 candidates, tick helpers prepare only immutable inputs: loaded columns, world-border eligibility, nearby player indices, and initial local cap decisions. Counts only increase during a pass, so rejected categories stay rejected. After a successful spawn the server rechecks positive decisions for that category against live player counts. It performs all random draws and spawn attempts in order, runs finalization, and commits entities serially. A one-lane pass skips helper dispatch.

The proposal path in `game/mobs/natural_spawning/parallel.rs` uses independent per-chunk random streams and stays unreachable until a serial-versus-parallel regression proves identical spawned entity state and subsequent level-random outputs, including rejected-cap and overlap cases. Do not enable it by changing the cutoff alone.
