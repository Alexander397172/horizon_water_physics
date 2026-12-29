
// One unit through a connected path. Intermediates receive and send the same
// amount, so only the two endpoints require writes.
#[derive(Debug, PartialEq)]
pub struct Transfer {
    pub from: Pos,
    pub movement: Move,
}

pub const MAX_VISITS: usize = 192;
pub const MAX_DEPTH: i32 = 8;
pub const SEARCHES_PER_TICK: usize = 48;

// Only search from an interface, never the interior of a uniform ocean.
// Full cells under the surface can connect two pools around a submerged sill.
pub fn interface(p: Pos, n: u8, mut read: impl FnMut(Pos)->Option<u8>) -> bool {
    if n == 0 || read(add(p,UP)).is_some_and(|v| v>0) { return false; }
    let mut wall = false;
    for d in SIDES {
        match read(add(p,d)) {
            Some(m) if m!=n => return true,
            None => wall=true,
            _ => {}
        }
    }
    (wall || n<8) && read(add(p,DOWN))==Some(8)
}

pub fn balance(p: Pos, n: u8, mut read: impl FnMut(Pos)->Option<u8>,
               mut open: impl FnMut(Pos,Pos)->bool) -> Option<Transfer> {
    settle_path(p,n,&mut read,&mut open,|_|true,&mut false)
}

pub fn settle_path(p:Pos,n:u8,mut read:impl FnMut(Pos)->Option<u8>,
    mut open:impl FnMut(Pos,Pos)->bool,mut donor:impl FnMut(Pos)->bool,
    clipped:&mut bool)->Option<Transfer> {
    use std::collections::HashSet;
    if !(1..=8).contains(&n) { return None; }
    let mut high = (p,if donor(p) {n} else {0});
    let mut low = (p,n);
    let mut seen = HashSet::with_capacity(MAX_VISITS);
    seen.insert(p);
    let mut queue = [p;MAX_VISITS];
    let mut end = 1;
    // Finish the surface first. This keeps deep water from consuming the
    // horizontal search budget at long, flat shorelines.
    let mut surface_end = 0;
    for pass in 0..2 {
        let mut i = 0;
        while i < end {
            let at = queue[i];
            i += 1;
            let dirs: &[Pos] = if pass==0 { &SIDES }
                else if i<=surface_end { &[DOWN] }
                else { &[SIDES[0],SIDES[1],SIDES[2],SIDES[3],UP,DOWN] };
            for &d in dirs {
                let q = add(at,d);
                if q[1]>p[1] || p[1]-q[1]>MAX_DEPTH || seen.contains(&q) { continue; }
                let Some(m @ 0..=8) = read(q) else { continue; };
                // Any discovered branch may become the donor. Require a
                // bidirectional path, including every intermediate boundary.
                if !open(at,q) || !open(q,at) { continue; }
                if q[1]<p[1] {
                    if m<8 && high.1==0 {continue;}
                    if m<8 && high.1>0 {
                        return Some(Transfer { from: high.0, movement:
                            Move { to:q, left:high.1-1, received:m+1 } });
                    }
                } else {
                    if m>high.1 && donor(q) { high=(q,m); }
                    if m<low.1 { low=(q,m); }
                    if high.1>=low.1+2 {
                        return Some(Transfer { from: high.0, movement:
                            Move { to:low.0, left:high.1-1, received:low.1+1 } });
                    }
                }
                // Air can receive water but cannot transmit pressure.
                if m>0 && end==MAX_VISITS { *clipped=true; }
                if m>0 && end<MAX_VISITS {
                    seen.insert(q);
                    queue[end]=q;
                    end+=1;
                }
            }
        }
        surface_end=end;
        if end==MAX_VISITS { *clipped=true; break; }
    }
    None
}

#[cfg(test)]
mod balance_tests {
    use super::*;
    const O: Pos=[0,0,0];

    fn settle(mut v: Vec<u8>) -> Vec<u8> {
        let total=v.iter().map(|&x|usize::from(x)).sum::<usize>();
        for round in 0..1024 {
            let mut active=false;
            for x in 0..v.len() {
                let p=[x as i32,0,0];
                let read=|[a,b,c]:Pos| {
                    if b==0 && c==0 { v.get(a as usize).copied() } else { None }
                };
                let pair=step(p,v[x],WATER,round+x,read)
                    .map(|movement|Transfer {from:p,movement})
                    .or_else(|| if interface(p,v[x],read) {
                        balance(p,v[x],read,|_,_|true)
                    } else { None });
                if let Some(Transfer {from,movement:m})=pair {
                    let i=from[0] as usize;
                    let j=m.to[0] as usize;
                    assert_ne!(i,j);
                    assert_eq!(v[i]+v[j],m.left+m.received);
                    assert!(m.left<=8 && m.received<=8);
                    assert!(v[i]*v[i]+v[j]*v[j]>m.left*m.left+m.received*m.received);
                    v[i]=m.left;
                    v[j]=m.received;
                    active=true;
                }
            }
            assert_eq!(v.iter().map(|&x|usize::from(x)).sum::<usize>(),total);
            if !active { return v; }
        }
        panic!("channel never settled")
    }

    #[test]
    fn stairs_and_remainder() {
        assert_eq!(settle(vec![8,7,6]),vec![7;3]);
        assert_eq!(settle(vec![8,7,6,5,4,3,2,1,0]),vec![4;9]);
        let mut long=vec![7;96];
        long[0]=8; long[95]=6;
        assert_eq!(settle(long),vec![7;96]);
        assert_eq!(settle(vec![8,7,8,7]),vec![8,7,8,7]);
        assert_eq!(settle(vec![2,1,0]),vec![1,1,1]);
    }

    #[test]
    fn all_four_cell_channels() {
        for code in 0..9usize.pow(4) {
            let v=settle((0..4).map(|i|((code/9usize.pow(i))%9) as u8).collect());
            assert!(v.iter().max().unwrap()-v.iter().min().unwrap()<=1);
        }
    }

    #[test]
    fn connected_below_and_blocked() {
        let read=|p|match p {
            [0,0,0]=>Some(8), [2,0,0]=>Some(6),
            [0..=2,-1,0]=>Some(8), _=>None
        };
        let t=balance(O,8,read,|_,_|true).unwrap();
        assert_eq!(t.from,O);
        assert_eq!(t.movement,Move{to:[2,0,0],left:7,received:7});
        assert!(balance(O,8,read,|_,q|q!=[1,-1,0]).is_none());
        assert!(balance(O,8,|q|if q==[1,-1,0] { None } else {read(q)},|_,_|true).is_none());
        assert!(balance(O,8,|q|if q==[1,-1,0] { Some(0) } else {read(q)},|_,_|true)
            .is_some_and(|t|t.movement.to==[1,-1,0]));
    }

    #[test]
    fn bounded_and_quiet() {
        assert!(!interface(O,8,|q|Some(if q[1]>0 {0}else{8})));
        let mut reads=0;
        assert!(balance(O,8,|_|{reads+=1;Some(8)},|_,_|true).is_none());
        assert!(reads<=6*MAX_VISITS);
    }
}
