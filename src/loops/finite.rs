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
        use mod_horizon_water_physics::physics::{WATER,LAVA,step,add,SIDES,UP,DOWN,
            interface,balance,Transfer,SEARCHES_PER_TICK};
        let b = t.behaviours;
        let p = t.pos;
        let old = t.level.block_state(p);
        let f = b.fluid(old);
        let (source,flow,rules) = match f.kind() {
            Water | FlowingWater => (Water,FlowingWater,WATER),
            Lava | FlowingLava => (Lava,FlowingLava,LAVA),
            _ => return LoopFlow::Continue,
        };
        // A waterlogged solid is not a free reservoir.
        if old != b.legacy_block(f) { return LoopFlow::Skip; }
        let now = LevelAccess::game_time(t.level);
        if self.time != now { self.time = now; self.count = 0; self.searches = 0; }
        if self.count >= 4096 {
            let _ = t.ticks.schedule_fluid(now,p,f.kind(),1);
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
        let mut border = false;
        let mut read = |q| {
            let q = pos(q);
            if q.y < LevelAccess::min_y(t.level) || q.y >= LevelAccess::max_y(t.level)
                || !t.level.within_world_border(q) { return None; }
            if !LevelAccess::is_loaded(t.level,q) {
                // A distant search touching an unloaded chunk must not
                // keep every shoreline cell on an 80-tick polling loop.
                if (q.x-p.x).abs()+(q.z-p.z).abs()<=1 { border=true; }
                return None;
            }
            let id = t.level.block_state(q);
            let other = b.fluid(id);
            if b.is_air(id) { Some(0) }
            else if other.kind().same_family(source) && b.legacy_block(other)==id {
                Some(other.amount())
            } else { None }
        };
        let local = step(origin,f.amount(),rules,self.phase,&mut read);
        let direct=local.is_some();
        let mut deferred=false;
        let transfer = if let Some(movement)=local {
            Some(Transfer { from:origin,movement })
        } else if source==Water && interface(origin,f.amount(),&mut read) {
            if self.searches>=SEARCHES_PER_TICK {
                deferred=true;
                None
            } else {
                self.searches+=1;
                balance(origin,f.amount(),&mut read,|a,c| {
                    t.level.allow_spread(horizon_world::level::Spread::Fluid,pos(a),pos(c))
                })
            }
        } else { None };
        let Some(Transfer { from, movement:m })=transfer else {
            if deferred || border {
                let delay=if deferred { 1 } else { 80 };
                let _ = t.ticks.schedule_fluid(now,p,f.kind(),delay);
            }
            return LoopFlow::Skip;
        };
        let trigger = p;
        let p = pos(from);
        let old = t.level.block_state(p);
        let q = pos(m.to);
        if direct && !t.level.allow_spread(horizon_world::level::Spread::Fluid,p,q) {
            return LoopFlow::Skip;
        }
        let before = t.level.block_state(q);
        let left = state(m.left);
        // Reject unrepresentable or stale levels before debit.
        let credit = state(m.received);
        if b.fluid(left).amount()!=m.left || b.fluid(credit).amount()!=m.received
            || b.fluid(old).amount()+b.fluid(before).amount()!=m.left+m.received {
            return LoopFlow::Skip;
        }
        if !b.set_block(t.level,t.ticks,p,left,3) { return LoopFlow::Skip; }
        // Neighbour callbacks can invalidate the target between the two writes.
        if t.level.block_state(q)!=before || !b.set_block(t.level,t.ticks,q,credit,3) {
            if t.level.block_state(p)==left {
                let _ = b.set_block(t.level,t.ticks,p,old,3);
            }
            return LoopFlow::Skip;
        }
        if trigger!=p && trigger!=q && b.fluid(t.level.block_state(trigger)).kind()==f.kind() {
            let _ = t.ticks.schedule_fluid(now,trigger,f.kind(),rules.delay);
        }
        for center in [from,m.to] {
            for d in [[0;3],UP,DOWN,SIDES[0],SIDES[1],SIDES[2],SIDES[3]] {
                let r = pos(add(center,d));
                if !LevelAccess::is_loaded(t.level,r) { continue; }
                let kind = b.fluid(t.level.block_state(r)).kind();
                if kind.same_family(source) {
                    let _ = t.ticks.schedule_fluid(now,r,kind,rules.delay);
                }
            }
        }
        LoopFlow::Skip
    }
}
