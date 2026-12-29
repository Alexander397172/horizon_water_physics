//! Pure integer solver. None is an impermeable or unavailable cell.
pub type Pos = [i32; 3];
pub const SIDES: [Pos; 4] = [[1,0,0],[0,0,1],[-1,0,0],[0,0,-1]];
pub const DOWN: Pos = [0,-1,0];
pub const UP: Pos = [0,1,0];
pub fn add(p: Pos, d: Pos) -> Pos { [p[0]+d[0],p[1]+d[1],p[2]+d[2]] }

#[derive(Clone, Copy)]
pub struct Rules { pub delay: i32, pub lateral: u8, pub fall: u8 }
pub const WATER: Rules = Rules { delay: 3, lateral: 4, fall: 8 };
pub const LAVA: Rules = Rules { delay: 15, lateral: 1, fall: 4 };

#[derive(Debug, PartialEq)]
pub struct Move { pub to: Pos, pub left: u8, pub received: u8 }

// One pair per callback. Prefer ledges, then lower neighbours.
// A last unit may slide directly over a drop but cannot wander on flat ground.
pub fn step(p: Pos, n: u8, rules: Rules, phase: usize,
            mut read: impl FnMut(Pos)->Option<u8>) -> Option<Move> {
    local_move(p,Cell::Free(n),rules,phase,|q|read(q).map(Cell::Free),|_,_|true)
}

include!("cells.rs");

// Search exclusively through connected liquid. No path through walls or unloaded cells.
pub fn outlet(start: Pos, mut read: impl FnMut(Pos)->Option<u8>) -> Option<Pos> {
    let mut queue = [start; 64];
    let mut end = 1;
    for i in 0..64 {
        if i >= end { break; }
        for d in [DOWN,SIDES[0],SIDES[1],SIDES[2],SIDES[3],UP] {
            let q = add(queue[i],d);
            match read(q) {
                Some(0) => return Some(q),
                Some(1..=8) if end < 64 && !queue[..end].contains(&q) => {
                    queue[end] = q;
                    end += 1;
                }
                _ => {}
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    const O: Pos = [0;3];
    #[test]
    fn conservation() {
        for r in [WATER,LAVA] { for n in 1..=8 { for m in 0..=8 {
            for d in [DOWN,SIDES[0]] {
                if let Some(t) = step(O,n,r,0,|p| (p==d).then_some(m)) {
                    assert_eq!(t.left+t.received,n+m);
                    assert!(t.received<=8 && t.left<n && t.to==d);
                }
            }
        }}}
    }
    #[test]
    fn gravity_and_edge() {
        assert_eq!(step(O,8,WATER,0,|_|Some(0)).unwrap().to,DOWN);
        assert!(step(O,1,WATER,0,|p|(p[1]==0).then_some(0)).is_none());
        assert_eq!(step(O,1,WATER,0,|p|(p[0]==1).then_some(0)).unwrap().to,SIDES[0]);
    }
    #[test]
    fn displaced() {
        assert_eq!(outlet(O,|p| match p { [0,1,0]=>Some(8),[0,2,0]=>Some(0),_=>None }),Some([0,2,0]));
        assert_eq!(outlet(O,|_|None),None);
        let mut calls=0;
        assert_eq!(outlet(O,|_|{calls+=1;Some(8)}),None);
        assert!(calls<=384);
    }
    #[test]
    fn sealed_channel() {
        let mut cells=[8,8,0,0];
        for i in 0..128 {
            let x=i%4;
            if let Some(t)=step([x as i32,0,0],cells[x],WATER,i,|[a,b,c]| {
                if b==0 && c==0 { cells.get(a as usize).copied() } else {None}
            }) {
                cells[x]=t.left;
                cells[t.to[0] as usize]=t.received;
            }
            assert_eq!(cells.iter().sum::<u8>(),16);
        }
        assert!(cells.iter().all(|n|*n>0));
        assert!(cells.windows(2).all(|a|a[0].abs_diff(a[1])<=1));
    }
}
include!("balance.rs");
