use super::{Bar,Config,Side,Signal,rr,round};
#[derive(Clone,Copy,Debug,PartialEq)] pub enum Regime { Up, Down, Range }
#[derive(Clone,Copy,Debug,PartialEq)] pub enum Rejection { Insufficient, InvalidData, NoSetup, NoTarget, RewardTooLow }
#[derive(Clone,Copy,Debug)] pub struct Evidence {pub signal:Signal,pub regime:Regime,pub atr:f64,pub volume_ratio:f64,pub structure_level:f64}
/// Aggregate only complete, contiguous UTC-aligned groups. Never use an unfinished higher timeframe.
pub fn aggregate(bars:&[Bar],base:u64,factor:u64)->Vec<Bar>{
 let Some(span)=base.checked_mul(factor) else{return vec![]};if base==0||factor==0{return vec![]}
 let mut out=Vec::new();let mut i=0;
 while i<bars.len(){let t=bars[i].time;if t%span!=0{i+=1;continue}let Ok(k)=usize::try_from(factor) else{break};let Some(end)=i.checked_add(k) else{break};if end>bars.len(){break}let group=&bars[i..end];
 if group.iter().enumerate().all(|(j,b)|b.valid()&&t.checked_add((j as u64)*base)==Some(b.time)){
 out.push(Bar{time:t,open:group[0].open,high:group.iter().map(|b|b.high).fold(f64::NEG_INFINITY,f64::max),low:group.iter().map(|b|b.low).fold(f64::INFINITY,f64::min),close:group[k-1].close,volume:group.iter().map(|b|b.volume).sum()});i=end
 }else{i+=1}}
 out
}
fn pivots(bars:&[Bar],high:bool)->Vec<(usize,f64)>{
 if bars.len()<5{return vec![]} (2..bars.len()-2).filter_map(|i|{let v=if high{bars[i].high}else{bars[i].low};if (i-2..=i+2).filter(|j|*j!=i).all(|j|if high{v>bars[j].high}else{v<bars[j].low}){Some((i,v))}else{None}}).collect()
}
/// Experimental alternative: higher timeframe swing structure + lower timeframe liquidity sweep.
pub fn analyze(bars:&[Bar],cfg:Config)->Result<Evidence,Rejection>{
 if !cfg.valid()||bars.iter().any(|b|!b.valid())||bars.windows(2).any(|w|w[0].time.checked_add(cfg.interval_ms)!=Some(w[1].time)){return Err(Rejection::InvalidData)}
 if bars.len()<160{return Err(Rejection::Insufficient)}
 let n=bars.len();let b=bars[n-1];let prev=&bars[..n-1];let higher=aggregate(prev,cfg.interval_ms,4);
 let hh=pivots(&higher,true);let ll=pivots(&higher,false);
 if hh.len()<2||ll.len()<2{return Err(Rejection::Insufficient)}
 let h1=hh[hh.len()-2].1;let h2=hh[hh.len()-1].1;let l1=ll[ll.len()-2].1;let l2=ll[ll.len()-1].1;
 let regime=if h2>h1&&l2>l1{Regime::Up}else if h2<h1&&l2<l1{Regime::Down}else{Regime::Range};
 let atr=prev[prev.len()-15..].windows(2).map(|w|(w[1].high-w[1].low).max((w[1].high-w[0].close).abs()).max((w[1].low-w[0].close).abs())).sum::<f64>()/14.;
 let avgvol=prev[prev.len()-20..].iter().map(|b|b.volume).sum::<f64>()/20.;
 if atr<=0.||avgvol<=0.{return Err(Rejection::NoSetup)}
 let recent=&prev[prev.len()-12..];let low=recent.iter().map(|x|x.low).fold(f64::INFINITY,f64::min);let high=recent.iter().map(|x|x.high).fold(f64::NEG_INFINITY,f64::max);
 let side=if regime!=Regime::Down&&b.low<low&&b.close>low&&b.close>b.open{Side::Long}else if regime!=Regime::Up&&b.high>high&&b.close<high&&b.close<b.open{Side::Short}else{return Err(Rejection::NoSetup)};
 let long=side==Side::Long;let entry=round(b.close,cfg.tick,long);let stop=round(if long{b.low-atr*0.1}else{b.high+atr*0.1},cfg.tick,!long);
 if stop<=0.||side.sign()*(entry-stop)<=0.{return Err(Rejection::NoSetup)}
 let mut targets:Vec<f64>=pivots(prev,long).into_iter().map(|(_,v)|v).filter(|v|side.sign()*(*v-entry)>0.).collect();
 targets.sort_by(|a,b|if long{a.total_cmp(b)}else{b.total_cmp(a)});
 let target=round(*targets.first().ok_or(Rejection::NoTarget)?,cfg.tick,!long);
 let ratio=rr(cfg,side,entry,stop,target);if target<=0.||!ratio.is_finite()||ratio<2.{return Err(Rejection::RewardTooLow)}
 Ok(Evidence{signal:Signal{time:b.time,side,entry,stop,target,rr:ratio},regime,atr,volume_ratio:b.volume/avgvol,structure_level:if long{low}else{high}})
}
#[cfg(test)]mod tests{use super::*;
fn b(t:u64)->Bar{Bar{time:t,open:10.,high:11.,low:9.,close:10.,volume:1.}}
#[test]fn complete_groups_only(){let a:Vec<_>=(0..9).map(|i|b(i*60)).collect();let r=aggregate(&a,60,4);assert_eq!(r.len(),2);assert_eq!(r[1].time,240);assert_eq!(r[0].volume,4.);}
#[test]fn gap_not_aggregated(){let a=vec![b(0),b(60),b(180),b(240),b(300),b(360),b(420)];let r=aggregate(&a,60,4);assert_eq!(r.len(),1);assert_eq!(r[0].time,240);}
}
