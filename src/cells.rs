// Only plants that inherently contain a full water state can turn into
// free water on drawdown. Ordinary waterlogged blocks keep their identity.
pub fn plant(name:&str)->bool {
    matches!(name,"minecraft:kelp"|"minecraft:kelp_plant"|
        "minecraft:seagrass"|"minecraft:tall_seagrass")
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Cell {
    Free(u8), // air, ordinary liquid or a water plant
    Wet,      // boolean waterlogged=true
    Dry,      // boolean waterlogged=false
}
impl Cell {
    pub fn amount(self)->u8 {
        match self {Self::Wet=>8,Self::Dry=>0,Self::Free(n)=>n}
    }
    pub fn surface(self)->Option<u8> {
        match self {Self::Dry=>None,other=>Some(other.amount())}
    }
}

// The engine has no partial waterlogged states. Restrict filling to
// downward flow; allowing lateral refill and drainage would alternate forever.
pub fn local_move(p:Pos, here:Cell, rules:Rules, phase:usize,
                  mut read:impl FnMut(Pos)->Option<Cell>,
                  mut open:impl FnMut(Pos,Pos)->bool)->Option<Move> {
    let n=here.amount();
    if n==0 || n>8 {return None;}
    let mut best=None;
    let mut score=0;
    for i in 0..5 {
        let down=i==0;
        let d=if down {DOWN} else {SIDES[phase.wrapping_add(i-1)%4]};
        let to=add(p,d);
        let Some(dest)=read(to) else {continue};
        let m=dest.amount();
        if m>=n || (dest==Cell::Dry && (!down || n!=8))
            || (here==Cell::Wet && m>0) || !open(p,to) {continue;}
        if down {
            let q=if here==Cell::Wet || dest==Cell::Dry {8} else {n.min(8-m).min(rules.fall)};
            return Some(Move{to,left:n-q,received:m+q});
        }
        let below=add(to,DOWN);
        let edge=matches!(read(below),Some(Cell::Free(0..=7))) && open(to,below);
        let q=if here==Cell::Wet {8} else if edge {n.min(8-m).min(rules.lateral)}
            else {((n-m)/2).min(rules.lateral)};
        let rank=(edge as u8)*9+n-m;
        if q>0 && rank>score {
            score=rank;
            best=Some(Move{to,left:n-q,received:m+q});
        }
    }
    best
}

// For the last 1/8, walk towards the nearest reachable drop only.
// A flat dry floor with no lower outlet does not cause a random walk.
pub fn slope(p:Pos,mut read:impl FnMut(Pos)->Option<Cell>,
             mut open:impl FnMut(Pos,Pos)->bool)->Option<Move> {
    let mut q=[(p,p,0u8);41]; // Manhattan ball of radius 4
    let mut end=1;
    for i in 0..41 {
        if i>=end {break;}
        let (at,first,depth)=q[i];
        if depth==4 {continue;}
        for d in SIDES {
            let next=add(at,d);
            if q[..end].iter().any(|v|v.0==next) || read(next)!=Some(Cell::Free(0))
                || !open(at,next) {continue;}
            let dir=if depth==0 {next} else {first};
            let bottom=add(next,DOWN);
            if matches!(read(bottom),Some(Cell::Free(0..=7))) && open(next,bottom) {
                return Some(Move{to:dir,left:0,received:1});
            }
            q[end]=(next,dir,depth+1);
            end+=1;
        }
    }
    None
}

// FF-style long surface sample after a clipped neighbourhood search.
// Vary the ray between retries instead of repeating the same truncated BFS.
pub fn surface_ray(p:Pos,n:u8,mut seed:u64,mut read:impl FnMut(Pos)->Option<Cell>,
                  mut open:impl FnMut(Pos,Pos)->bool)->Option<Transfer> {
    if n<3 || read(p)!=Some(Cell::Free(n)) {return None;}
    let mut at=p;
    let main=(seed as usize)&3;
    let side=(main+if seed&4==0 {1}else{3})%4;
    let diagonal=seed&8!=0;
    for _ in 0..32 {
        seed=seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        let next=add(at,SIDES[if diagonal && seed>>63!=0 {side}else{main}]);
        let Cell::Free(m)=read(next)? else {return None;};
        if m==0 || m>n || !open(at,next)
            || read(add(next,UP)).is_some_and(|v|v.amount()>0) {return None;}
        if n-m>=2 {
            return Some(Transfer{from:p,movement:Move{to:next,left:n-1,received:m+1}});
        }
        at=next;
    }
    None
}

#[cfg(test)]
mod audit {
    use super::*;
    use Cell::*;
    const P:Pos=[0;3];
    #[test]
    fn container_matrix() {
        for a in (1..=8).map(Free).chain([Wet]) {
            for b in (0..=8).map(Free).chain([Dry,Wet]) {
                for d in [DOWN,SIDES[0]] {
                    let read=|p|(p==d).then_some(b);
                    assert!(local_move(P,a,WATER,0,read,|_,_|false).is_none());
                    if let Some(m)=local_move(P,a,WATER,0,read,|_,_|true) {
                        assert_eq!(m.left+m.received,a.amount()+b.amount());
                        assert!(m.left<a.amount() && m.received<=8);
                        if a==Wet {assert_eq!(m.left,0);}
                        if b==Dry {assert_eq!((d,m.received),(DOWN,8));}
                    }
                }
            }
        }
        assert_eq!(local_move(P,Wet,WATER,0,|_|Some(Free(0)),|_,_|true).unwrap().received,8);
        assert_eq!(local_move(P,Free(8),WATER,0,|_|Some(Dry),|_,_|true).unwrap().left,0);
    }
    #[test]
    fn plants_drain_without_creating_water() {
        for id in ["minecraft:kelp","minecraft:kelp_plant","minecraft:seagrass","minecraft:tall_seagrass"] {
            assert!(plant(id));
            let mv=local_move(P,Free(8),WATER,0,|p|(p==SIDES[0]).then_some(Free(0)),|_,_|true).unwrap();
            assert_eq!((mv.left,mv.received),(4,4));
        }
        assert!(!plant("minecraft:oak_slab"));
    }
    #[test]
    fn locked_relay_is_not_a_partial_donor() {
        let read=|q|match q { [0,0,0]|[1,0,0]=>Some(8),[2,0,0]=>Some(5),_=>None };
        let t=settle_path(P,8,read,|_,_|true,|q|q!=P,&mut false).unwrap();
        assert_eq!(t.from,[1,0,0]);
        assert!(settle_path(P,8,read,|_,_|true,|_|false,&mut false).is_none());
    }
    #[test]
    fn unloaded_then_ready() {
        let a=[15,62,0];
        for ready in [false,true] {
            let read=|p|(ready && p==[16,62,0]).then_some(Free(0));
            assert_eq!(local_move(a,Free(8),WATER,0,read,|_,_|true).is_some(),ready);
        }
    }
    #[test]
    fn final_unit_finds_a_drop_and_stops_on_flat_ground() {
        let read=|p|match p { [1..=4,0,0]|[4,-1,0]=>Some(Free(0)),_=>None };
        assert_eq!(slope(P,read,|_,_|true).unwrap().to,[1,0,0]);
        assert!(slope(P,read,|_,b|b!=[2,0,0]).is_none());
        assert!(slope(P,|p|(p[1]==0).then_some(Free(0)),|_,_|true).is_none());
    }
    #[test]
    fn long_ray_stops_at_unavailable_cell() {
        let read=|p|match p { [0..=23,0,0]=>Some(Free(8)),[24,0,0]=>Some(Free(6)),_=>None };
        let t=surface_ray(P,8,0,read,|_,_|true).unwrap();
        assert_eq!((t.movement.left,t.movement.received),(7,7));
        assert!(surface_ray(P,8,0,|p|if p[0]==16 {None} else {read(p)},|_,_|true).is_none());
    }
}
