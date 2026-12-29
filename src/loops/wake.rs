fn drain_pending(game: &mut Game<'_>) {
    let dim=game.dim.level().key().id();
    let work=mod_horizon_water_physics::pending::take(dim);
    if work.is_empty() { return; }
    game.with_level(|b,level,ticks| {
        let now=LevelAccess::game_time(level);
        for [x,y,z] in work {
            if !LevelAccess::is_loaded(level,BlockPos::new(x,y,z)) {
                mod_horizon_water_physics::pending::park(dim,[x,y,z]);
                continue;
            }
            let mut retry=false;
            for [dx,dy,dz] in [[0,0,0],[1,0,0],[-1,0,0],[0,1,0],[0,-1,0],[0,0,1],[0,0,-1]] {
                let p=BlockPos::new(x+dx,y+dy,z+dz);
                if !LevelAccess::is_loaded(level,p) || p.y<LevelAccess::min_y(level)
                    || p.y>=LevelAccess::max_y(level) { continue; }
                let k=b.fluid(level.block_state(p)).kind();
                if k.same_family(horizon_world::fluid::FluidKind::Water)
                    || k.same_family(horizon_world::fluid::FluidKind::Lava) {
                    retry |= matches!(ticks.schedule_fluid(now,p,k,1),
                        horizon_core::ticks::ScheduleResult::MissingChunk);
                }
            }
            if retry { mod_horizon_water_physics::pending::push(dim,[x,y,z]); }
        }
    });
}
