//! Experimental closed-bar strategy and conservative paper execution. No order placement.
use std::collections::{BTreeMap, VecDeque};
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bar { pub time: u64, pub open: f64, pub high: f64, pub low: f64, pub close: f64, pub volume: f64 }
impl Bar { pub fn valid(&self) -> bool { [self.open,self.high,self.low,self.close,self.volume].iter().all(|v|v.is_finite()) && self.low>0. && self.volume>=0. && self.high>=self.open.max(self.close) && self.low<=self.open.min(self.close) } }
#[derive(Clone, Copy, Debug, PartialEq)] pub enum Side { Long, Short }
impl Side { fn sign(self)->f64 { if self==Self::Long {1.} else {-1.} } }
#[derive(Clone, Copy, Debug)] pub struct Config { pub interval_ms:u64, pub fee_bps:f64, pub slippage_bps:f64, pub tick:f64, pub expiry_bars:u64 }
impl Config { pub fn valid(self)->bool { self.interval_ms>0 && self.expiry_bars>0 && self.expiry_bars.checked_mul(self.interval_ms).is_some() && self.tick.is_finite() && self.tick>0. && [self.fee_bps,self.slippage_bps].iter().all(|x|x.is_finite() && *x>=0. && *x<1000.) } }
#[derive(Clone, Copy, Debug, PartialEq)] pub struct Signal { pub time:u64, pub side:Side, pub entry:f64, pub stop:f64, pub target:f64, pub rr:f64 }
#[derive(Clone, Copy, Debug, PartialEq)] pub enum Outcome { Tp, Sl, Expired, Unknown }
#[derive(Clone, Copy, Debug)] pub struct Record { pub signal:Signal, pub entered:Option<u64>, pub closed:u64, pub outcome:Outcome, pub net_return:Option<f64> }
#[derive(Clone, Copy, Debug)] struct Active { signal:Signal, entered:Option<(u64,f64)> }
#[derive(Debug, PartialEq)] pub enum Error { InvalidConfig, InvalidBar, OutOfOrder, Gap, UnknownPair, DuplicatePair, Stale }
fn cost(c:Config, a:f64,b:f64)->f64 { (a+b)*(c.fee_bps+c.slippage_bps)/10000. }
fn rr(c:Config,s:Side,e:f64,sl:f64,tp:f64)->f64 { let risk=s.sign()*(e-sl)+cost(c,e,sl); let reward=s.sign()*(tp-e)-cost(c,e,tp); if risk>0. {reward/risk} else {0.} }
fn round(x:f64,tick:f64,up:bool)->f64 { if up {(x/tick).ceil()*tick} else {(x/tick).floor()*tick} }
/// Candidate: trend-aligned breakout of the last 12 closed bars; target is a previously confirmed pivot. No future bars.
fn candidate(h:&VecDeque<Bar>,c:Config)->Option<Signal> {
 if h.len()<80 {return None;} let a:Vec<_>=h.iter().copied().collect(); let n=a.len(); let b=a[n-1]; let prev=&a[n-13..n-1];
 let hi=prev.iter().map(|x|x.high).fold(f64::NEG_INFINITY,f64::max); let lo=prev.iter().map(|x|x.low).fold(f64::INFINITY,f64::min);
 let avg=|k:usize| a[n-1-k..n-1].iter().map(|x|x.close).sum::<f64>()/k as f64;
 let vol=prev.iter().map(|x|x.volume).sum::<f64>()/12.; if vol<=0. || b.volume<vol*1.2 {return None;}
 let side=if b.close>hi && avg(12)>avg(48) {Side::Long} else if b.close<lo && avg(12)<avg(48) {Side::Short} else {return None;};
 let long=side==Side::Long; let e=round(b.close,c.tick,long); let sl=round(if long {lo-c.tick} else {hi+c.tick},c.tick,!long);
 if sl<=0. || side.sign()*(e-sl)<=0. {return None;}
 // Nearest historical barrier, not a manufactured 2R target or a farther target beyond a nearer barrier.
 let mut targets=Vec::new(); for i in 2..n-13 { let v=if long {a[i].high} else {a[i].low}; let pivot=(i-2..=i+2).filter(|j|*j!=i).all(|j|if long {v>a[j].high} else {v<a[j].low}); if pivot && side.sign()*(v-e)>0. {targets.push(v);} }
 targets.sort_by(|a,b| if long {a.total_cmp(b)} else {b.total_cmp(a)}); let tp=round(*targets.first()?,c.tick,!long); let r=rr(c,side,e,sl,tp);
 if tp<=0. || !r.is_finite() || r<2. {return None;} Some(Signal{time:b.time,side,entry:e,stop:sl,target:tp,rr:r})
}
#[derive(Debug)] pub struct Pair { alternative:bool, cfg:Config, bars:VecDeque<Bar>, active:Option<Active>, pub records:Vec<Record>, stale:bool }
impl Pair {
 pub fn new(cfg:Config)->Result<Self,Error> { if !cfg.valid(){return Err(Error::InvalidConfig);} Ok(Self{alternative:false,cfg,bars:VecDeque::new(),active:None,records:Vec::new(),stale:false}) }
 pub fn new_research(cfg:Config)->Result<Self,Error>{let mut p=Self::new(cfg)?;p.alternative=true;Ok(p)}
 pub fn signal(&self)->Option<Signal>{self.active.map(|a|a.signal)}
 pub fn is_stale(&self)->bool{self.stale}
 pub fn entered(&self)->bool{self.active.and_then(|a|a.entered).is_some()}
 fn finish(&mut self,a:Active,time:u64,outcome:Outcome,exit:Option<f64>){let net=a.entered.zip(exit).map(|((_,e),x)|(a.signal.side.sign()*(x-e)-cost(self.cfg,e,x))/e); self.records.push(Record{signal:a.signal,entered:a.entered.map(|x|x.0),closed:time,outcome,net_return:net}); self.active=None;}
 /// A missing bar blocks processing until the missing bars are replayed in order.
 pub fn push(&mut self,b:Bar)->Result<(),Error>{
  if !b.valid(){return Err(Error::InvalidBar);} if let Some(last)=self.bars.back(){if b.time<=last.time{return Err(Error::OutOfOrder);} if last.time.checked_add(self.cfg.interval_ms)!=Some(b.time){self.stale=true;return Err(Error::Gap);}} self.stale=false;
  if let Some(mut a)=self.active {let s=a.signal; let long=s.side==Side::Long;
   if a.entered.is_none(){
    if b.time.saturating_sub(s.time)>self.cfg.expiry_bars*self.cfg.interval_ms {self.finish(a,b.time,Outcome::Expired,None);}
    else if (long && b.low<=s.entry)||(!long && b.high>=s.entry) {a.entered=Some((b.time,s.entry)); self.active=Some(a); // Limit fill assumed at quoted entry; ordering within bar is unknown.
     let sl=if long {b.low<=s.stop} else {b.high>=s.stop}; let tp=if long {b.high>=s.target} else {b.low<=s.target};
     if sl { self.finish(a,b.time,Outcome::Sl,Some(if long {s.stop.min(b.open)} else {s.stop.max(b.open)})); } else if tp {self.finish(a,b.time,Outcome::Unknown,None);}
    }
   } else { let sl=if long {b.low<=s.stop} else {b.high>=s.stop}; let tp=if long {b.high>=s.target} else {b.low<=s.target};
    if sl && tp {self.finish(a,b.time,Outcome::Unknown,None);} else if sl {self.finish(a,b.time,Outcome::Sl,Some(if long {s.stop.min(b.open)} else {s.stop.max(b.open)}));} else if tp {self.finish(a,b.time,Outcome::Tp,Some(s.target));}
   }
  }
  let was_active=self.active.is_some(); let closed_here=self.records.last().map_or(false,|r|r.closed==b.time); self.bars.push_back(b); if self.bars.len()>512{self.bars.pop_front();}
  if !was_active && !closed_here {if let Some(s)=if self.alternative {analysis::analyze(self.bars.make_contiguous(),self.cfg).ok().map(|e|e.signal)} else {candidate(&self.bars,self.cfg)}{self.active=Some(Active{signal:s,entered:None});}} Ok(())
 }
}
#[derive(Default)] pub struct Radar { pairs:BTreeMap<String,Pair>, order:Vec<String> }
impl Radar {
 pub fn add(&mut self,name:String,cfg:Config)->Result<(),Error>{self.add_pair(name,Pair::new(cfg)?)}
 pub fn add_research(&mut self,name:String,cfg:Config)->Result<(),Error>{self.add_pair(name,Pair::new_research(cfg)?)}
 fn add_pair(&mut self,name:String,p:Pair)->Result<(),Error>{if self.pairs.contains_key(&name){return Err(Error::DuplicatePair);}self.order.push(name.clone()); self.pairs.insert(name,p);Ok(())}
 pub fn push(&mut self,name:&str,b:Bar)->Result<(),Error>{self.pairs.get_mut(name).ok_or(Error::UnknownPair)?.push(b)}
 pub fn pair(&self,name:&str)->Option<&Pair>{self.pairs.get(name)}
 pub fn ranking(&self)->Vec<&str>{let mut names:Vec<_>=self.order.iter().map(String::as_str).collect(); names.sort_by_key(|n|{let p=&self.pairs[*n]; (p.signal().is_none(),std::cmp::Reverse(p.signal().map_or(0,|s|s.time)))});names}
}
#[cfg(test)] mod tests {use super::*;
 fn cfg()->Config{Config{interval_ms:60,fee_bps:4.,slippage_bps:2.,tick:0.01,expiry_bars:3}}
 fn bar(t:u64,o:f64,h:f64,l:f64,c:f64)->Bar{Bar{time:t,open:o,high:h,low:l,close:c,volume:10.}}
 fn active()->Pair{let mut p=Pair::new(cfg()).unwrap();p.active=Some(Active{signal:Signal{time:0,side:Side::Long,entry:100.,stop:98.,target:108.,rr:rr(cfg(),Side::Long,100.,98.,108.)},entered:None});p}
 #[test] fn fees_reduce_rr(){assert!(rr(cfg(),Side::Long,100.,98.,104.)<2.);assert!(rr(cfg(),Side::Short,100.,102.,94.)>2.);}
 #[test] fn gap_requires_replay(){let mut p=Pair::new(cfg()).unwrap();p.push(bar(0,100.,101.,99.,100.)).unwrap();assert_eq!(p.push(bar(120,100.,101.,99.,100.)),Err(Error::Gap));assert!(p.is_stale());p.push(bar(60,100.,101.,99.,100.)).unwrap();p.push(bar(120,100.,101.,99.,100.)).unwrap();assert!(!p.is_stale());}
 #[test] fn entry_and_tp(){let mut p=active();p.push(bar(60,101.,103.,99.,102.)).unwrap();assert!(p.entered());p.push(bar(120,102.,109.,101.,108.)).unwrap();assert_eq!(p.records[0].outcome,Outcome::Tp);assert!(p.signal().is_none());}
 #[test] fn ambiguous_bar(){let mut p=active();p.push(bar(60,101.,103.,99.,102.)).unwrap();p.push(bar(120,102.,109.,97.,100.)).unwrap();assert_eq!(p.records[0].outcome,Outcome::Unknown);assert!(p.records[0].net_return.is_none());}
 #[test] fn expiry_not_loss(){let mut p=active();p.push(bar(240,105.,106.,104.,105.)).unwrap();assert_eq!(p.records[0].outcome,Outcome::Expired);assert!(p.records[0].net_return.is_none());}
 #[test] fn radar_research_is_independent(){let mut r=Radar::default();r.add_research("A".into(),cfg()).unwrap();r.add("B".into(),cfg()).unwrap();assert!(r.pair("A").unwrap().alternative);assert!(!r.pair("B").unwrap().alternative);r.push("A",bar(0,100.,101.,99.,100.)).unwrap();assert!(r.pair("B").unwrap().bars.is_empty());}
 #[test] fn priority_restored(){let mut r=Radar::default();r.add("A".into(),cfg()).unwrap();r.add("B".into(),cfg()).unwrap();r.pairs.insert("B".into(),active());assert_eq!(r.ranking(),vec!["B","A"]);r.push("B",bar(60,100.,101.,97.,98.)).unwrap();assert_eq!(r.ranking(),vec!["A","B"]);}
}

#[cfg(target_arch = "wasm32")]
mod browser;

pub mod analysis;

pub mod profile;
