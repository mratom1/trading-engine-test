//! Historical market profile, fitted exclusively on closed training candles.
use crate::{Bar,Config};
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Profile { pub samples:usize,pub end_time:u64,pub median_range:f64,pub range_p90:f64,pub volume_median:f64,pub trend_fraction:f64 }
fn quantile(mut v:Vec<f64>,p:f64)->f64{v.sort_by(f64::total_cmp);v[((v.len()-1) as f64*p).floor() as usize]}
impl Profile {
 pub fn fit(bars:&[Bar],cfg:Config)->Option<Self>{
 if !cfg.valid()||bars.len()<160||bars.iter().any(|b|!b.valid())||bars.windows(2).any(|w|w[0].time.checked_add(cfg.interval_ms)!=Some(w[1].time)){return None}
 let ranges:Vec<_>=bars.windows(2).map(|w|(w[1].high-w[1].low).max((w[1].high-w[0].close).abs()).max((w[1].low-w[0].close).abs())/w[0].close).collect();
 let vols=bars.iter().map(|b|b.volume).collect();
 let trending=bars.windows(49).filter(|w|{let movement=(w[48].close-w[0].close).abs();let path=w.windows(2).map(|x|(x[1].close-x[0].close).abs()).sum::<f64>();path>0.&&movement/path>0.35}).count();
 Some(Self{samples:bars.len(),end_time:bars.last()?.time,median_range:quantile(ranges.clone(),0.5),range_p90:quantile(ranges,0.9),volume_median:quantile(vols,0.5),trend_fraction:trending as f64/(bars.len()-48) as f64})
 }
}
#[cfg(test)]mod tests{use super::*;#[test]fn profile_requires_valid_history(){let c=Config{interval_ms:60,tick:0.01,fee_bps:5.,slippage_bps:3.,expiry_bars:12};let mut a:Vec<_>=(0..200).map(|i|Bar{time:i*60,open:100.,high:102.,low:99.,close:100.,volume:10.}).collect();let p=Profile::fit(&a,c).unwrap();assert_eq!(p.samples,200);assert!((p.median_range-0.03).abs()<1e-10);a[90].time+=1;assert!(Profile::fit(&a,c).is_none());}}
