// Injected by Horizon into horizon_client::game::fluid_ticks.
#[derive(Default)]
pub struct FiniteFluids {
    time: i64,
    count: usize,
    searches: usize,
    phase: usize,
}
impl FluidTickSlot for FiniteFluids {
    fn before(&mut self, t: &mut FluidTick<'_, '_, '_, '_>) -> LoopFlow {
        use horizon_world::fluid::FluidKind::{Water,FlowingWater,Lava,FlowingLava};
        use mod_horizon_water_physics::physics::{WATER,LAVA,add,SIDES,UP,DOWN,Cell,plant,local_move,slope,
            interface,settle_path,Transfer,SEARCHES_PER_TICK};
        let b = t.behaviours;
        let p = t.pos;
        let old = t.level.block_state(p);
        let f = b.fluid(old);
        let (source,flow,rules) = match f.kind() {
            Water | FlowingWater => (Water,FlowingWater,WATER),
            Lava | FlowingLava => (Lava,FlowingLava,LAVA),
            _ => return LoopFlow::Continue,
        };
        use horizon_core::geometry::{Direction,ShapeOp,VoxelShape};
        use horizon_core::ticks::ScheduleResult;
        use horizon_world::registry::BlockStateId;
        let dim=t.level.dimension.key().id();
        let classify=|id:BlockStateId| {
            if b.is_air(id) {return Some(Cell::Free(0));}
            let fluid=b.fluid(id);
            if fluid.kind().same_family(source) {
                if id==b.legacy_block(fluid) {return Some(Cell::Free(fluid.amount()));}
                if source==Water {
                    if t.level.native_state_block(id).is_some_and(plant) {
                        return Some(Cell::Free(fluid.amount()));
                    }
                    if fluid.amount()==8 && t.level.native_state_property(id,"waterlogged")==Some("true") {
                        return Some(Cell::Wet);
                    }
                }
            } else if source==Water && b.is_liquid_container(id)
                && b.can_place_liquid(id,Water,false)
                && t.level.native_state_property(id,"waterlogged")==Some("false") {
                return Some(Cell::Dry);
            }
            None
        };
        let Some(here)=classify(old) else {return LoopFlow::Skip;};
        let now = LevelAccess::game_time(t.level);
        if self.time != now { self.time = now; self.count = 0; self.searches = 0; }
        if self.count >= 4096 {
            if t.ticks.schedule_fluid(now,p,f.kind(),1)==ScheduleResult::MissingChunk {
                mod_horizon_water_physics::pending::push(dim,[p.x,p.y,p.z]);
            }
            return LoopFlow::Skip;
        }
        self.count += 1;
        self.phase = self.phase.wrapping_add(1);
        let pos = |[x,y,z]: [i32; 3]| BlockPos::new(x,y,z);
        let origin = [p.x,p.y,p.z];
        let state = |n: u8| b.legacy_block(match n {
            0 => FluidState::EMPTY,
            8 => FluidState::new(source,8,false),
            _ => FluidState::new(flow,n,false),
        });
        let border=std::cell::Cell::new(false);
        let read=|v| {
            let q=pos(v);
            if q.y<LevelAccess::min_y(t.level) || q.y>=LevelAccess::max_y(t.level)
                || !t.level.within_world_border(q) {return None;}
            let (x,z)=t.ticks.alias().block(q.x,q.z);
            if !LevelAccess::is_loaded(t.level,q)
                || t.ticks.fluids.chunk(BlockPos::new(x,q.y,z).chunk()).is_none() {
                border.set(true);
                return None;
            }
            classify(t.level.block_state(q))
        };
        let open=|a,c| {
            let (a,c)=(pos(a),pos(c));
            let dir=match (c.x-a.x,c.y-a.y,c.z-a.z) {
                (1,0,0)=>Direction::East,(-1,0,0)=>Direction::West,
                (0,0,1)=>Direction::South,(0,0,-1)=>Direction::North,
                (0,1,0)=>Direction::Up,(0,-1,0)=>Direction::Down,_=>return false,
            };
            let sa=b.collision_shape(t.level.block_state(a)).unwrap_or(VoxelShape::empty_ref());
            let sc=b.collision_shape(t.level.block_state(c)).unwrap_or(VoxelShape::empty_ref());
            if !sa.is_empty() || !sc.is_empty() {
                let (Ok(left),Ok(right))=(sa.face_shape(dir),sc.face_shape(dir.opposite()))
                    else {return false;};
                let Ok(covered)=left.join(&right,ShapeOp::OR) else {return false;};
                if !VoxelShape::block().join_is_not_empty(&covered,ShapeOp::ONLY_FIRST)
                    .unwrap_or(false) {return false;}
            }
            t.level.allow_spread(horizon_world::level::Spread::Fluid,a,c)
        };
        let surface=|v|read(v).and_then(Cell::surface);
        let local=local_move(origin,here,rules,self.phase,&read,&open);
        let mut deferred=false;
        let mut clipped=false;
        let mut transfer=if let Some(movement)=local {
            Some(Transfer{from:origin,movement})
        } else if source==Water && (f.amount()==1 || interface(origin,f.amount(),&surface)) {
            if self.searches>=SEARCHES_PER_TICK {
                deferred=true;
                None
            } else {
                self.searches+=1;
                let drop=if f.amount()==1 {slope(origin,&read,&open)} else {None};
                drop.map(|movement|Transfer{from:origin,movement}).or_else(||
                    settle_path(origin,f.amount(),&surface,&open,
                        |q|matches!(read(q),Some(Cell::Free(1..=8))),&mut clipped))
            }
        } else {None};
        if clipped && transfer.is_none() && f.amount()>2 && old==b.legacy_block(f) {
            let seed=(now as u64).wrapping_mul(0x9e3779b97f4a7c15)
                ^ (p.pack() as u64).rotate_left(17) ^ (self.phase as u64).rotate_left(3);
            transfer=mod_horizon_water_physics::physics::surface_ray(
                origin,f.amount(),seed.rotate_right(23),&read,&open);
        }
        let Some(Transfer{from,movement:m})=transfer else {
            // A clipped search isn't proof of equilibrium. Only maintain
            // a slow retry at a genuine downhill interface, not in flat seas.
            let gradient=clipped && SIDES.iter().any(|&d|
                surface(add(origin,d)).is_some_and(|n| n>0 && n<f.amount()));
            if deferred || border.get() || gradient {
                let delay=if deferred {1} else if border.get() {40} else {120};
                if t.ticks.schedule_fluid(now,p,f.kind(),delay)==ScheduleResult::MissingChunk {
                    mod_horizon_water_physics::pending::push(dim,origin);
                }
            }
            return LoopFlow::Skip;
        };
        let trigger=p;
        let p=pos(from);
        let old=t.level.block_state(p);
        let q=pos(m.to);
        let before=t.level.block_state(q);
        let encode=|id,n|match classify(id)? {
            Cell::Free(_) => Some(state(n)),
            Cell::Wet if n==0 => t.level.native_state_with_property(id,"waterlogged","false"),
            Cell::Dry if n==8 => t.level.native_state_with_property(id,"waterlogged","true"),
            _=>None,
        };
        let (Some(left),Some(credit))=(encode(old,m.left),encode(before,m.received))
            else {return LoopFlow::Skip;};
        // Reject unrepresentable or stale levels before debit.

        if b.fluid(left).amount()!=m.left || b.fluid(credit).amount()!=m.received
            || b.fluid(old).amount()+b.fluid(before).amount()!=m.left+m.received {
            return LoopFlow::Skip;
        }
        if !b.set_block(t.level,t.ticks,p,left,3) {
            mod_horizon_water_physics::pending::push(dim,from);
            return LoopFlow::Skip;
        }
        // Neighbour callbacks can invalidate the target between the two writes.
        if t.level.block_state(p)!=left || t.level.block_state(q)!=before || !b.set_block(t.level,t.ticks,q,credit,3) {
            if t.level.block_state(p)==left {
                let _ = b.set_block(t.level,t.ticks,p,old,3);
            }
            mod_horizon_water_physics::pending::push(dim,from);
            return LoopFlow::Skip;
        }
        if trigger!=p && trigger!=q && b.fluid(t.level.block_state(trigger)).kind()==f.kind() {
            if t.ticks.schedule_fluid(now,trigger,f.kind(),rules.delay)==ScheduleResult::MissingChunk {
                mod_horizon_water_physics::pending::push(dim,origin);
            }
        }
        for center in [from,m.to] {
            for d in [[0;3],UP,DOWN,SIDES[0],SIDES[1],SIDES[2],SIDES[3]] {
                let r = pos(add(center,d));
                if !LevelAccess::is_loaded(t.level,r) { continue; }
                let kind = b.fluid(t.level.block_state(r)).kind();
                if kind.same_family(source) {
                    if t.ticks.schedule_fluid(now,r,kind,rules.delay)==ScheduleResult::MissingChunk {
                        mod_horizon_water_physics::pending::push(dim,center);
                    }
                }
            }
        }
        LoopFlow::Skip
    }
}
