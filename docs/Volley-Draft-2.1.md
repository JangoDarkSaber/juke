# Volley

**A language for game developers · Draft 2.1 · 24 December 2026**

> **Overtaken on 25 December 2026:** the plan with two tiers below is dropped. Volley becomes one language for gameplay and engine code, compiled to native code. [rules.md](rules.md) has its rules. What this draft says about time, tuning and live edits still holds.

One language, two tiers. The first release lets a designer change a jump in a running game. The second stage tests whether the same language should also own the memory and parallel work behind that game.

**What changed since draft 2.** Bevy is the first host. Every host must use the C interface, Bevy included. Running the player controller exposed three timing problems, and all three are fixed here: tweens that ran a tick too long (section 2), movement lost between back-to-back tweens (section 2), and jumps whose height depended on the tick rate (section 5). Section 11 lists every rule and its status.

## What ships first

| Stage | Deliverable | Exit test |
| --- | --- | --- |
| 1 · Gameplay | A `play` bytecode runtime embedded in Bevy through the C interface. Include handles, tasks, fixed ticks, live tuning and reload. | A designer changes an existing player's jump unaided. A second player keeps a deliberate override. |
| Early experiment | A small checker for ownership and nested references. Start it during stage 1, independently of the runtime. | Accept the safe loader and reject its unsafe variants before building a scheduler. |
| 2 · Engine | Prototype `engine` modules, arenas, native code and jobs. Compare the same workload with Rust. | Keep the tier only if it earns its implementation and maintenance cost. |

### Design priorities

1. **Predictable frame time.** Expose allocation, bound work and avoid garbage collection pauses.
2. **Fast iteration.** Target less than one second from saving a gameplay change to seeing it in the running game.
3. **Safety by default.** Keep unsafe operations explicit and confined to engine code.
4. **Readable gameplay.** Designers and reviewers should be able to trace behavior from the file.
5. **Brevity.** Prefer shorter forms when they preserve the priorities above.

Volley leaves rendering, physics, audio and entity storage to the host. A built-in engine, an entity-component system and C++ source compatibility remain outside its scope.

**Status.** The player controller in sections 4 and 5 compiles and runs in two separate prototypes, one in a browser and one in Rust behind the C interface. The contract example in section 6 and everything in sections 7 and 8 are still proposals that no compiler has checked. No designer has tried Volley yet.

## 1. The language and its host

Both tiers share static types, expressions and function calls. A module selects the rules for an entire file. The first runtime accepts `play` modules and calls a small set of host services. A future engine compiler must preserve those same gameplay rules.

### Shared vocabulary

| Form | Meaning |
| --- | --- |
| `let`, `var`, `const` | An immutable binding, a mutable binding and a compile-time constant. Struct fields can have defaults. |
| `T?`, `else { return }` | An optional value and an early exit on absence. Safe code has no unchecked null. |
| `Result<T, E>`, `try` | Handle failure explicitly or propagate it. A change of error type requires a declared conversion. |
| `match`, `if`, `&&` | Exhaustive matching on variants, conditional expressions and short-circuit conjunction. |
| `struct`, `[T]`, `Handle<T>` | A record, a slice and a checked identity. Prefer composition, interfaces and generics to class inheritance. |

### The C boundary

**Every host reaches Volley through one engine-independent C header.** This is mandatory. It applies to Rust hosts too, even where a direct Rust connection would be easier, because a shortcut for the first engine would become a requirement for the next one. Three rules enforce it:

- The runtime library offers no Rust interface, so a Rust host has nothing else to call.
- The header names no engine, and the runtime depends on no engine.
- A second host written in plain C must replay a recorded game exactly before a change to the header is accepted.

**Version 1 of the interface never calls the host.** The host passes in what it knows at the start of a tick: input, and whether each body is on the ground. The runtime returns movement requests and messages for the host to read. This removes re-entrant calls, and errors that would cross between languages, by design. A world may be used by one thread at a time.

Version 1 offers one fixed set of host types: a character body, directional input, and the `Update` and `Move` events. Letting a host register its own types, events and services comes next. When it does, a host declaration must describe argument retention, allocation, blocking, I/O and dependence on the clock. Gameplay calls require an explicit export, and a pointer-free signature alone gives no permission. A false declaration is a host bug.

The compiler checks each `@on` handler against its event signature. The host owns raw pointers and translates object identities into handles.

### Effects and ownership answer different questions

Effects describe what a call can do. Ownership determines which resources it may change. A scene reset consumes exclusive authority over that scene's arena. Gameplay never receives that authority. Even the owner must wait for active borrows and external users to finish. A wrapper called `reset_scene_memory()` gains no authority by hiding the argument.

The first runtime checks declared exports. General effect inference remains an experiment. Raw pointers require `unsafe` in engine code. Gameplay always checks bounds.

Gameplay can infer the frame or scene arena for a visible allocation. If the lifetime is unclear, reject the allocation. A value saved across ticks cannot borrow frame storage.

## 2. A simulation tick

Simulation runs at a fixed rate chosen by the project. Rendering can run at a different rate. The host supplies one input snapshot and a fixed `dt` per simulated tick. A paused simulation advances neither tasks nor game time. A button edge belongs to one tick, even when several ticks share a frame.

| Phase | What the runtime does |
| --- | --- |
| 1 · Commit | Between ticks, atomically install an accepted reload and its tuning values. Capture input and queue events in a stable recorded order. |
| 2 · Update | Call `@on(Update)` handlers in stable object order. Clear per-tick contributions and queue new tasks. |
| 3 · Tasks | Run ready tasks on the gameplay thread in creation order until they suspend or finish. Include tasks queued by Update. Tasks spawned here first run next tick. |
| 4 · Move | Call `@on(Move)` once per active object. The host applies the movement request, including this tick's task contributions. |
| 5 · Retire | Release completed task slots and reclaim retired objects after temporary accesses end. Delay reuse while external work still holds data. |

**Contributions add up.** Several things may push the same object in one tick: gravity, a dash, a moving platform. Clear a contribution once, in Update, and add to it with `+=` everywhere else. Assigning with `=` silently discards what came before.

### Ownership and cancellation

A `Handle<T>` carries a slot and generation within its world. Destruction immediately invalidates new lookups and cancels owned tasks before further resumes. Physical removal waits for a safe boundary. A stale generation never resolves to the next occupant.

`get()` gives temporary access. It cannot escape, survive `await` or persist beyond the current callback. A mutable access excludes conflicting access to the same object. The prototype must check aliases it cannot exclude statically.

Task state comes from a bounded, reusable pool. Ordinary `spawn` allows independent tasks. The proposed `replace` operation starts one task per owner and key, cancelling the previous one only on success. Failure leaves the previous task intact and returns an error. Cancellation releases resources without requiring a final line of gameplay code to run.

### Time rules

1. **Count whole ticks first.** A duration `d` at `r` ticks per second lasts `n = max(1, ceil(d * r - 0.001))` ticks. The small allowance absorbs rounding in `d`. `tween` and `sleep` both use `n`.
2. **A tween yields exactly `n` times.** Step `k` yields `k * dt / d`, starting at `k = 1` in the task's first tick. Step `n` yields exactly 1. Cancellation has no final yield.
3. **One tween step per task per tick.** When a second tween follows the first, its first step waits for the next tick.
4. **`sleep(d)` resumes `n` ticks later.**

Draft 2 decided the last step by comparing `k * dt / d` with 1. In 32-bit arithmetic that comparison can fall just short, so a 0.8 s tween at 50 Hz ran 41 ticks instead of 40. The same thing happened in 30 of 1,400 combinations of duration and tick rate. Without rule 3, the last step of one tween and the first step of the next land in the same tick. When the code assigns a value, the second overwrites the first: two 0.90 m dashes in a row covered 1.79 m.

## 3. Live tuning and hot reload

Changing `jump_speed` from 7.5mps to 9mps should change the next jump of a player already in the level. Its position, velocity and input history must survive the edit.

### Defaults, overrides and state

A `@tuning` record holds editable defaults. An instance reads the current default unless it has an explicit override for that field. The editor records override presence separately from the value. Gameplay reads the effective value. An ordinary struct initializer still runs only at construction.

| Before the edit | After the default changes to 9mps |
| --- | --- |
| A inherits 7.5mps | A reads 9mps on the next tick. |
| B explicitly sets 7.5mps | B keeps 7.5mps even though it equaled the old default. |
| C overrides with 8mps | C keeps 8mps. Clearing the override restores 9mps. |
| A dash already captured its speed | Its local copy is stable. A new dash reads the new value. |

### Reload is one transaction

Compile and validate the complete candidate before pausing at a tick boundary. Prepare migrations separately. Commit code, state and tuning together, or discard the entire candidate and explain which dependency blocked it.

| Edit | Proposed behavior |
| --- | --- |
| Function body | New calls use new code. Suspended tasks keep their old code and the helpers it needs until completion. |
| Field added or renamed | Initialize additions on existing objects. Preserve values and overrides for explicit `@renamed_from` mappings. |
| Field removed or type changed | Drop an unused field. Require a checked migration for a type change. Refuse either edit if a live dependency would become invalid. |
| Layout held by a job or C code | Refuse the edit while the old layout is in use. Refuse when compatibility cannot be established. |

**Required failure case.** Suspend `dash`. In a single save, remove `Player.push` and its uses from the new code and edit a tuning value. The old task can still write that field, so reject both edits. Identify the field, owner and task in the diagnostic. Retry after the task ends.

**Waiting saves.** When a running task is the only obstacle, the host may hold the save and retry at each tick boundary until it goes in or the file changes again. It must say what it is waiting for. A designer should not have to save the same file twice.

## 4. A player controller

The following two sections form one `play` module. Input direction is dimensionless. The host supplies a movement vector with length at most one, a collision body and a grounded flag. The dash normalizes nonzero input.

```text
play module player

const LONG_AGO = 99s

@tuning
struct Tuning {
    run_speed: Speed = 6mps
    jump_speed: Speed = 7.5mps
    gravity: Acceleration = 20mps2
    dash_speed: Speed = 12mps
    coyote_time: Seconds = 0.10s
    jump_buffer: Seconds = 0.12s
}

struct Player {
    body: Handle<CharacterBody>
    tuning: Tuning
    vel: Velocity3 = Velocity3.zero
    push: Displacement3 = Displacement3.zero
    air_time: Seconds = LONG_AGO
    press_age: Seconds = LONG_AGO
}

@on(Update)
fn update(me: Handle<Player>, input: Input, dt: Seconds) {
    var p = me.get() else { return }
    p.push = Displacement3.zero
    let body = p.body.get() else { return }

    p.air_time = if body.on_ground { 0s } else { p.air_time + dt }
    p.press_age = if input.jump.pressed { 0s } else { p.press_age + dt }

    p.vel.x = input.move.x * p.tuning.run_speed
    p.vel.z = input.move.y * p.tuning.run_speed
    if body.on_ground && p.vel.y < 0mps { p.vel.y = 0mps }

    if p.air_time <= p.tuning.coyote_time &&
       p.press_age <= p.tuning.jump_buffer {
        p.vel.y = p.tuning.jump_speed
        p.air_time = LONG_AGO
        p.press_age = LONG_AGO
    }

    // Move at the average of this tick's start and end speeds, so the tick rate cannot change the jump
    let fall = p.tuning.gravity * dt
    p.vel.y -= fall
    p.push.y += fall * dt * 0.5

    let dir = Vec3(input.move.x, 0.0, input.move.y)
    if input.dash.pressed && !dir.is_zero() {
        let action = dash(me, dir.normalized(), p.tuning.dash_speed)
        if me.replace("dash", action).is_err() { log.warn("Dash unavailable") }
    }
}
```

Here `push` is the extra displacement for one tick. Clearing it before task execution prevents a cancelled dash from leaving the player sliding. Constructing an action captures arguments. Its body starts only when scheduled.

## 5. Movement that ignores the tick rate

### Jumping

Under constant gravity, the distance covered in a tick is the average of the start and end speeds, times `dt`. The controller moves by the end speed and adds the missing half step to `push`. The jump then follows the exact curve, whatever the tick rate.

| Tick rate | Jump height, draft 2 | Jump height, draft 2.1 |
| --- | --- | --- |
| 30 Hz | 1.533 m | 1.406 m |
| 60 Hz | 1.469 m | 1.406 m |
| 120 Hz | 1.438 m | 1.406 m |
| 240 Hz | 1.422 m | 1.406 m |

The formula gives 7.5² / (2 × 20) = 1.406 m. Because a jump is only sampled once per tick, the highest sampled point can sit up to 3 mm below the true peak at 30 Hz. At 60 Hz this lowers existing jumps by about 6 cm, so retune any level built around the old height.

**What still depends on the tick rate.** Button presses, landings and the two jump allowances are noticed on tick boundaries. At 60 Hz they can be up to 17 ms late.

### Dashing

A dash that slows linearly from 12 m/s to rest in 0.15 s contributes 0.90 m in free space. Track total distance traveled and apply the difference each tick. The total includes the last partial interval even when the duration spans a fractional number of ticks.

```text
async fn dash(me: Handle<Player>, dir: Vec3, speed: Speed) {
    let duration = 0.15s
    let reach = speed * duration * 0.5
    var previous = 0m
    for await t in tween(duration) {
        let distance = reach * ease_out_quad(t)
        var p = me.get() else { return }
        p.push += dir * (distance - previous)
        previous = distance
    }
}

@on(Move)
fn move_player(me: Handle<Player>, dt: Seconds) {
    let p = me.get() else { return }
    var body = p.body.get() else { return }
    body.move(p.vel * dt + p.push)
}
```

The library curve `ease_out_quad(t)` equals `t * (2.0 - t)`. The increments sum to the final distance. With a unit direction, no collisions, no cancellation and no other motion, the following results isolate the dash.

| Tick rate | Velocity at start of tick | Velocity at end of tick | Distance differences |
| --- | --- | --- | --- |
| 60 Hz | 1.00 m | 0.80 m | 0.90 m |
| 120 Hz | 0.95 m | 0.85 m | 0.90 m |

The running prototypes cover 0.90 m at 30, 50, 60, 120 and 144 Hz. A dash started in mid-air leaves the jump height unchanged. Collisions are still to be tested in a real physics engine.

### Quantities keep their units

Seconds, Distance, Speed, Acceleration, Degrees and Radians are distinct. Scaling a quantity by a plain number preserves its unit. `Speed * Seconds` yields distance. `Acceleration * Seconds` yields speed. A ratio of like quantities is dimensionless. The same rules apply to vectors.

The suffixes `s`, `ms`, `m`, `mps`, `mps2` and `deg` are proposed spellings. Test readability with designers before settling them. The compiler must reject adding a duration to a speed or passing degrees to a radians parameter.

## 6. Contracts and numerical tests

Expected failures are values. A failed development contract is a fault. Stop and log the failed gameplay task or handler. Earlier writes remain visible. An engine fault stops the program with a crash report.

```text
play module combat

fn damage_after_armor(base: f32, armor: f32) -> f32
    requires finite(base), finite(armor), base >= 0.0, armor >= 0.0
    ensures result >= 0.0, result <= base
{
    return base * (100.0 / (100.0 + armor))
}

test "100 armor halves damage" {
    assert damage_after_armor(50.0, 100.0) == 25.0
}

test "zero armor preserves fractional damage" {
    assert damage_after_armor(1.311, 0.0) == 1.311
}
```

### Why the grouping matters

Multiplying first can round upward or overflow. At zero armor, 1.310999990 becomes 1.311000109. Dividing first bounds the factor between zero and one. Code generation must preserve the grouping.

| Test inputs | Multiply first · failures | Divide first · failures |
| --- | --- | --- |
| 10,000 base values, zero armor | 610 | 0 |
| 5,000,000 seeded pairs | 295,499 | 0 |

### Reproduce the checks

These tests use binary32 arithmetic in NumPy. Versions 2.3.5 and 2.5.3 give the same counts. The seeded run samples nonnegative finite bit patterns. Its failure rate has no implied frequency in real gameplay.

```python
import numpy as np

def check(b, a):
    c = np.float32(100)
    with np.errstate(over="ignore", under="ignore"):
        for y in (b * c / (c + a), b * (c / (c + a))):
            print(np.count_nonzero(~((0 <= y) & (y <= b))))

check((np.arange(1, 10001) / 1000).astype("f4"), np.float32(0))
rng = np.random.Generator(np.random.PCG64(42))
bits = rng.integers(0, 0x7f800000, (5_000_000, 2), dtype=np.uint32)
check(*bits.view(np.float32).T)
```

## 7. Ownership and jobs

Build a checker for this section while developing the gameplay runtime. It can operate on a handful of typed examples before there is a native compiler. Its first job is to decide whether every borrowed buffer stays valid for as long as its mesh needs it.

| Resource | Proposed rule |
| --- | --- |
| Frame, scene and game arenas | Frame data expires after the frame, scene data at unload and game data at shutdown. Storing a shorter-lived reference in longer-lived data is an error. |
| Custom arena | One owner. Moving transfers responsibility. Copying is an error. Scope exit, `try` and cancellation all initiate cleanup. |
| Allocation access | `mut Arena` permits exclusive allocation into stable storage. It grants no right to reset or release existing storage. Allocation may not invalidate earlier results. |
| An owning struct | A struct may own one arena directly. Views into it move with the owner. The backing storage stays in place. Other references must outlive the struct. |
| Returned data | `[Mesh] in mem` covers every reachable borrowed field, including nested slices. Each must live in `mem` or outlive it. A handle still requires a checked lookup. |

Infer a result region when there is one unambiguous source. Otherwise require an explicit region such as `in mem`. Even an inferred region must pass the same recursive check. Returning a view into a local arena without returning its owner fails.

### Jobs declare all access

A job runs on a worker. Inputs are read-only unless marked `mut`. Two reads may overlap. A write requires exclusive access to the affected storage until completion. The checker must include aliases, captured state and helper calls. Reject a job with unknown shared writes. Allow conflicting jobs in an explicit sequence.

A job holds its inputs until completion. Cancelling its waiter discards delivery of the result. Storage stays alive until the worker and any external consumers finish. The runtime accounts for this memory even after cancellation and limits concurrent loads.

**Checker test.** Make `Mesh.parse` return a vertex slice into `scratch` while storing the mesh record in `mem`. Reject the program and identify the nested field. Copying the vertices into `mem` must make the same program pass.

## 8. Streaming a chunk

This stage 2 sample separates file data, scratch storage and the chunk. `MB` measures bytes in millions. Each operation declares how its errors convert to `LoadError`. An allocation that exceeds its budget returns `OutOfMemory`.

```text
engine module streaming

enum LoadError { Missing, Corrupt, OutOfMemory, UploadFailed }

struct Chunk {
    mem: Arena
    meshes: [Mesh] in mem
    uploads: UploadBatch = UploadBatch.empty
}

job decode(bytes: [u8], mem: mut Arena, scratch: mut Arena)
    -> Result<[Mesh] in mem, LoadError>
{
    let raw = try lz4.unpack(bytes, mut scratch)
    let table = try MeshTable.parse(raw)
    var out = try List<Mesh>.new(mut mem)
    for entry in table.entries {
        let mesh = try Mesh.parse(entry, mut mem)
        try out.push(mesh, mut mem)
    }
    return Ok(out.items())
}

async fn load_chunk(path: Path) -> Result<Chunk, LoadError> {
    var mem = try Arena.new(64 * MB)
    var file_mem = try Arena.new(32 * MB)
    var scratch = try Arena.new(64 * MB)
    let bytes = try await file.read(path, mut file_mem)
    let meshes = try await run(decode(bytes, mut mem, mut scratch))
    return Ok(Chunk { mem, meshes })
}

async fn stream_in(world: Handle<World>, path: Path)
    -> Result<(), LoadError>
{
    var chunk = try await load_chunk(path)
    for mesh in chunk.meshes {
        await frame_budget(2ms)
        try gpu.upload_copy(mesh, mut chunk.uploads)
    }
    var w = world.get() else { return Ok(()) }
    try w.chunks.add(chunk, mut w.mem)
    return Ok(())
}
```

The world owns the task. `upload_copy` copies into a host pool before returning. Dropping the batch retires pending uploads after GPU completion. `frame_budget` continues if time remains in this frame's shared allowance, otherwise it waits for the next frame. Split oversized uploads in advance.

## 9. The Rust comparison

All three builds use Bevy. Volley needs to show where a shared language makes a repeated engineering task easier. A fast particle loop alone would establish only that the implementation can compete on that workload.

| Build | Question it answers |
| --- | --- |
| A · Bevy with Rust gameplay | What can the team already achieve with its preferred Rust libraries, tools and hot reload strategy? |
| B · Bevy with Volley gameplay | Does the gameplay runtime improve iteration and designer independence enough to justify the C boundary? |
| C · Volley engine modules and gameplay in Bevy | Does sharing types and checks remove measurable work or catch errors that remain in B? |

**Give build A a fair chance.** Build A must keep its tuning numbers in a settings file that reloads while the game runs, because any competent Rust team would do that. Volley then has to win on what a settings file cannot do: changing behavior, checking units, protecting overrides and refusing unsafe edits.

Use the same assets, hardware, fixed tick, optimization level and input recordings. Allow idiomatic implementations. Count generated adapter upkeep as well as hand-written changes. Separate first-time tool setup from costs that recur on each edit.

### Run the same changes

1. **Tune a jump.** Change a live default with one inherited and one overridden player. Record time from save to visible effect and any programmer assistance.
2. **Change behavior.** Add a double jump. Record whether a designer could do it, and how long it took.
3. **Change a shared type.** Rename a field used by gameplay and the host. Attempt an incompatible edit during an active dash. Count declarations, adapter edits and errors caught before running.
4. **Stress a loader.** Unload during I/O, decode and upload. Seed a nested scratch reference and a conflicting writer. Record rejection, diagnosis, peak memory and the slowest frame.
5. **Run 100,000 particles.** Record throughput, worst frame, memory and allocations. Check the results against the same reference trajectory before comparing speed.

### Decision rule

Set the hardware budget, acceptable overhead and minimum worthwhile improvement with the test team before the trial. Publish raw timings and failures. Compare B with A for the gameplay decision and C with B for the engine decision.

Keep the engine tier only if it adds value. Require a repeatable reduction in cross-boundary maintenance or an additional enforceable safety guarantee, while meeting the agreed frame and memory limits. If the only difference is syntax, ship gameplay alone and maintain the C interface.

## 10. Release tests and later work

### First release

Use the same bytecode runtime for development and the first packaged game. Strip out reloading in a packaged build. A native gameplay backend can follow if measured costs justify it. Require the same recorded inputs to produce the same gameplay results in both backends before switching.

| Test | Evidence required | Status |
| --- | --- | --- |
| Iteration | Have a designer change a jump without help. Report save-to-effect times, including the slowest edit, against the one-second target. | Not started with designers. In a test with no graphics card, saves went live in 34 to 64 ms. |
| Scheduling | Replay the same simulation inputs with different render rates. Test pause, double dash, owner destruction and pool exhaustion. Verify bounded memory, stable ordering and no leftover movement. | Covered by automated tests, except pausing in Bevy. |
| Reload | Try inherited and overridden defaults, a rejected layout change and a successful retry. Confirm that a rejected save changes nothing. | Covered by automated tests. |
| Host integration | Ship a small playable scene through one C adapter. Record frame time, allocation and task counts. Test stale handles, call restrictions and handler faults. | The scene runs in Bevy. Frame time and allocation are not recorded yet. |

### Engine experiment and longer-term targets

- **Native code and layout.** Start with C output for the engine prototype. Compare `Soa<T>` with `[T]` using the same particle loop. Aim for performance within 10% of a hand-written C++ reference. Treat a row of separate arrays as a temporary view.
- **Determinism.** A future `@deterministic` module restricts clocks, frame budgets, unordered iteration, unseeded randomness and nondeterministic calls. Specify floating-point rules and stable event, task and job result order. Compare state every tick for an hour on two platforms.
- **Interop and tools.** Revisit native gameplay, C header import, C++ adapters, a cross-tier debugger, a profiler, formatting, editor support and the target of building 500,000 lines in under 10 seconds after the first game.

### Review and AI assistance

Keep contracts and tests near code. Put approval in version control with required reviewers for protected branches. Drop `@draft` from the language. Proposed tools include `volley guide`, `volley check --json`, signature search and `volley review` for changes to allocations, dependencies, contracts and tests.

The AI trial remains a research target. With the guide and compiler, solve at least 40 of 50 gameplay tasks and have a developer explain each accepted result. Record the task set, model and retry budget. This trial does not block the first release.

## 11. Status of every rule

"Keep" retains the proposed behavior. "Revise" adds a constraint or changes how it works. "Replace" retires the old rule. Rules 1 to 11 answer the gaps found by the sample programs in the first draft. Rules 12 to 17 are new in this one.

| No. | Decision | Rule in this draft | Section |
| --- | --- | --- | --- |
| 1 | Keep | Check `@on` handler signatures against declared host events. | 1–2 |
| 2 | Revise | Temporary `get()` access ends before suspension. Invalidate handles on destruction. Reclaim storage only after existing users finish. | 2 |
| 3 | Replace | Preserve units when scaling. Speed, acceleration, time and distance compose by dimension. | 5 |
| 4 | Keep | Store task state in a bounded, reusable pool. Surface failures to the caller. | 2 |
| 5 | Revise | Yield one exact final 1 on normal completion, on a step chosen by rule 12. Integrate dash distance independently of the last velocity sample. | 2, 5 |
| 6 | Revise | An owning struct moves its arena and dependent views together. Keep backing storage stable. | 7 |
| 7 | Keep | Require `mut Arena` for allocation. Restrict reset and release to the exclusive owner. | 7 |
| 8 | Revise | Infer only unambiguous lifetimes. Check all nested references against the declared or inferred result region. | 7 |
| 9 | Keep | Scope exit releases owned arenas. A successful return transfers ownership. Treat budget exhaustion as an explicit error. | 7–8 |
| 10 | Revise | Protect storage until all outstanding jobs, I/O and external consumers finish. Retire it without blocking the frame. | 7–8 |
| 11 | Revise | Check the frame budget before each bounded upload. Keep wall-clock decisions outside deterministic simulation. | 8, 10 |
| 12 | New | Turn a duration into a whole number of ticks before starting a tween or sleep. | 2 |
| 13 | New | Allow one tween step per task per tick. | 2 |
| 14 | New | Move by the average of a tick's start and end speeds under constant acceleration. | 5 |
| 15 | New | Clear a contribution once per tick and add to it everywhere else. | 2 |
| 16 | New | Reach every host through the C interface, including Rust hosts. | 1 |
| 17 | New | Let a host hold a save that only a running task is blocking, and say so. | 3 |

### Still open

Are the unit spellings easy to read? How much of the ownership checker can be inferred? What happens under sustained memory pressure? Can the runtime explain a refused reload well enough for a designer to resolve it? Should the standard library do the averaging in rule 14, so that gameplay code cannot get it wrong?

Decide these with the prototype. Compile-time execution, shader authoring, mod sandboxing and a general effect system remain separate proposals.
