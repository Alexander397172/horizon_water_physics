pub mod physics;

use mod_api::{self, BlockUpdateFlags, EntityPlaceEvent, Flow, Hooks, LevelHost, Placement, ServerHost};

#[derive(Default)]
struct WaterPhysics;

#[mod_api::horizon_mod]
impl Hooks for WaterPhysics {
    fn entity_place(&self, host: &mut dyn ServerHost, event: &mut EntityPlaceEvent) -> Flow {
        let Some(level) = event.placer.and_then(|e| e.level(host)) else {
            return Flow::Continue;
        };
        let pos = |p: mod_api::BlockPos| [p.x,p.y,p.z];
        let origin = pos(event.pos);
        let fluid = |id: &str| matches!(id,"minecraft:water"|"minecraft:lava");
        // Do not partially displace multi-block placements.
        if let Placement::Multi(parts) = &event.placement {
            return if parts.iter().any(|b| level.block(host,pos(b.pos))
                .is_some_and(|k| fluid(&k.id(host)))) { Flow::Cancel } else { Flow::Continue };
        }
        let Some(old) = level.block_state(host,origin) else { return Flow::Continue; };
        let name = old.block().id(host);
        if !fluid(&name) { return Flow::Continue; }
        if host.block_state_string(event.state).is_some_and(|s|s.contains("waterlogged=true")) {
            return if name=="minecraft:water" && Some(old)==host.block_state_id("minecraft:water") {
                Flow::Continue
            } else { Flow::Cancel };
        }
        let Some(air) = host.block_state_id("minecraft:air") else { return Flow::Cancel; };
        let target = physics::outlet(origin,|p| {
            if !level.is_loaded(host,p) { return None; }
            let state = level.block_state(host,p)?;
            if state == air { Some(0) }
            else if state.block() == old.block() { Some(8) }
            else { None }
        });
        let Some(dst) = target else { return Flow::Cancel; };
        let flags = BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS;
        // Move the entire state (including partial level) before placement.
        if !matches!(level.set_block(host,origin,air,flags),Ok(true)) { return Flow::Cancel; }
        if level.block_state(host,dst) != Some(air)
            || !matches!(level.set_block(host,dst,old,flags),Ok(true)) {
            if level.block_state(host,origin)==Some(air) {
                let _ = level.set_block(host,origin,old,flags);
            }
            return Flow::Cancel;
        }
        Flow::Continue
    }
}
