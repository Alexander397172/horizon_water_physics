pub mod physics;
pub mod pending;

use mod_api::{self, BlockUpdateFlags, EntityPlaceEvent, Flow, Hooks, LevelHost, Placement, ServerHost};

#[derive(Default)]
struct WaterPhysics;

#[mod_api::horizon_mod]
impl Hooks for WaterPhysics {
    // Direct calls from chunk postprocessing and LevelRef bypass fluids.tick.
    fn fluid_tick(&self, _: &dyn LevelHost, e: &mut mod_api::FluidTickEvent<'_>) -> Flow {
        if !matches!(e.fluid,"water"|"lava") { return Flow::Continue; }
        pending::push(e.dimension.key().id(),[e.pos.x,e.pos.y,e.pos.z]);
        Flow::Cancel
    }

    fn create_fluid_source(&self, host:&dyn LevelHost, e:&mut mod_api::CreateFluidSourceEvent) {
        if matches!(host.state_block(e.state),Some("minecraft:water"|"minecraft:lava"))
            || host.state_block(e.state).is_some_and(physics::plant)
            || host.state_property(e.state,"waterlogged")==Some("true") {
            e.can_convert=false;
        }
    }

    fn block_changed(&self, host:&dyn LevelHost, e:&mut mod_api::BlockChangedEvent) {
        // Pure liquid writes already wake both neighbourhoods in the slot.
        let plain=|s|matches!(host.state_block(s),Some("minecraft:air"|"minecraft:water"|"minecraft:lava"));
        if plain(e.old) && plain(e.new) { return; }
        if !plain(e.new) && !plain(e.old)
            && ![e.old,e.new].iter().any(|s|host.state_fluid_state(*s).is_some_and(|f|!f.is_empty())) {
            return;
        }
        pending::push(e.dimension.key().id(),[e.pos.x,e.pos.y,e.pos.z]);
    }
    fn chunk_load(&self, _: &mut dyn ServerHost, e:&mut mod_api::ChunkLoadEvent<'_>) {
        pending::loaded(e.dimension,e.chunk);
    }
    fn server_stopped(&self, _: &mut dyn ServerHost, _: &mut mod_api::ServerStoppedEvent) {
        pending::clear();
    }
    fn entity_place(&self, host: &mut dyn ServerHost, event: &mut EntityPlaceEvent) -> Flow {
        let Some(level) = event.placer.and_then(|e| e.level(host)) else {
            return Flow::Continue;
        };
        let pos = |p: mod_api::BlockPos| [p.x,p.y,p.z];
        let origin = pos(event.pos);
        let fluid = |id: &str| matches!(id,"minecraft:water"|"minecraft:lava") || physics::plant(id);
        // Do not partially displace multi-block placements.
        if let Placement::Multi(parts) = &event.placement {
            return if parts.iter().any(|b| level.block(host,pos(b.pos))
                .is_some_and(|k| fluid(&k.id(host)))) { Flow::Cancel } else { Flow::Continue };
        }
        let Some(old) = level.block_state(host,origin) else { return Flow::Continue; };
        let name = old.block().id(host);
        let wet=|s|host.block_state_string(s).is_some_and(|v|v.contains("waterlogged=true"));
        if !fluid(&name) && !wet(old) { return Flow::Continue; }
        let carried=if physics::plant(&name) || wet(old) {
            let Some(water)=host.block_state_id("minecraft:water") else {return Flow::Cancel;};
            water
        } else {old};
        let placing=event.state.block().id(host);
        if physics::plant(&placing) || wet(event.state) {
            return if Some(carried)==host.block_state_id("minecraft:water") {
                Flow::Continue
            } else { Flow::Cancel };
        }
        let Some(air) = host.block_state_id("minecraft:air") else { return Flow::Cancel; };
        let target = physics::outlet(origin,|p| {
            if !level.is_loaded(host,p) { return None; }
            let state = level.block_state(host,p)?;
            if state == air { Some(0) }
            else if state.block()==carried.block()
                || (name!="minecraft:lava" && physics::plant(&state.block().id(host))) { Some(8) }
            else { None }
        });
        let Some(dst) = target else { return Flow::Cancel; };
        let flags = BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS;
        // Move the entire state (including partial level) before placement.
        if !matches!(level.set_block(host,origin,air,flags),Ok(true)) { return Flow::Cancel; }
        if level.block_state(host,dst) != Some(air)
            || !matches!(level.set_block(host,dst,carried,flags),Ok(true)) {
            if level.block_state(host,origin)==Some(air) {
                let _ = level.set_block(host,origin,old,flags);
            }
            return Flow::Cancel;
        }
        Flow::Continue
    }
}
