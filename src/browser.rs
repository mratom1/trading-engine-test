use super::*;
use std::cell::RefCell;
thread_local! { static PAIRS: RefCell<Vec<Pair>> = const { RefCell::new(Vec::new()) }; }
#[no_mangle] pub extern "C" fn radar_add(tick:f64)->i32 {
 PAIRS.with(|p| { let mut p=p.borrow_mut(); match Pair::new(Config{interval_ms:900000,fee_bps:5.,slippage_bps:3.,tick,expiry_bars:12}) {Ok(pair)=>{p.push(pair);(p.len()-1) as i32},Err(_)=>-1}})
}
#[no_mangle] pub extern "C" fn radar_push(id:u32,time:f64,open:f64,high:f64,low:f64,close:f64,volume:f64)->i32 {
 PAIRS.with(|p| {let mut p=p.borrow_mut();let Some(pair)=p.get_mut(id as usize) else{return -1};match pair.push(Bar{time:time as u64,open,high,low,close,volume}) {Ok(())=>0,Err(Error::Gap)=>-2,Err(Error::OutOfOrder)=>-3,Err(_)=>-1}})
}
#[no_mangle] pub extern "C" fn radar_signal(id:u32,field:u32)->f64 {
 PAIRS.with(|p|{let p=p.borrow();let Some(pair)=p.get(id as usize) else{return f64::NAN};let Some(s)=pair.signal() else{return f64::NAN};match field {0=>s.time as f64,1=>if s.side==Side::Long{1.}else{-1.},2=>s.entry,3=>s.stop,4=>s.target,5=>s.rr,6=>if pair.entered(){1.}else{0.},_=>f64::NAN}})
}
#[no_mangle] pub extern "C" fn radar_record_count(id:u32)->u32 {PAIRS.with(|p|p.borrow().get(id as usize).map_or(0,|p|p.records.len() as u32))}
#[no_mangle] pub extern "C" fn radar_record(id:u32,index:u32,field:u32)->f64 {
 PAIRS.with(|p|{let p=p.borrow();let Some(r)=p.get(id as usize).and_then(|p|p.records.get(index as usize)) else{return f64::NAN};let s=r.signal;match field{0=>s.time as f64,1=>if s.side==Side::Long{1.}else{-1.},2=>s.entry,3=>s.stop,4=>s.target,5=>s.rr,6=>r.entered.map_or(f64::NAN,|t|t as f64),7=>r.closed as f64,8=>match r.outcome{Outcome::Tp=>1.,Outcome::Sl=>2.,Outcome::Expired=>3.,Outcome::Unknown=>4.},9=>r.net_return.unwrap_or(f64::NAN),_=>f64::NAN}})
}
