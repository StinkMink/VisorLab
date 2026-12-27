//! Experimental shared countdown-ring detector; validate against live captures.
pub fn respawning(p: &[u8]) -> bool {
    if p.len()!=48*48*3 { return false; }
    let (mut white,mut red,mut ring,mut center)=(0usize,0usize,0usize,0usize);
    for y in 0..48 { for x in 0..48 {
        let dx=(x as f32+0.5-24.)/24.; let dy=(y as f32+0.5-24.)/24.;
        let d=(dx*dx+dy*dy).sqrt(); let i=(y*48+x)*3;
        let (r,g,b)=(p[i],p[i+1],p[i+2]);
        let light=r.min(g).min(b)>175 && r.max(g).max(b)-r.min(g).min(b)<55;
        let crimson=r>115 && r as i16>g as i16+45 && r as i16>b as i16+35;
        if (0.43..=0.61).contains(&d) { ring+=1; if light {white+=1;} if crimson {red+=1;} }
        if d<0.26 && light {center+=1;}
    }}
    ring>0 && white*100>=ring*18 && red*100>=ring*10 && (white+red)*100>=ring*48 && center>=3
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn rejects_plain() {
        assert!(!respawning(&[])); assert!(!respawning(&vec![0;48*48*3]));
        assert!(!respawning(&vec![255;48*48*3]));
    }
}
