use trading_engine::{Bar,Config,Pair};
use std::{env,fs::File,io::{BufRead,BufReader}};
fn main()->Result<(),Box<dyn std::error::Error>>{
 let args:Vec<_>=env::args().collect(); if args.len()!=4 {return Err("Usage: trading_engine candles.csv interval_ms tick_size".into());}
 let mut p=Pair::new(Config{interval_ms:args[2].parse()?,tick:args[3].parse()?,fee_bps:5.,slippage_bps:3.,expiry_bars:12}).map_err(|e|format!("{e:?}"))?;
 for (i,line) in BufReader::new(File::open(&args[1])?).lines().enumerate(){let l=line?;if i==0 && l.starts_with("time,"){continue;}let v:Vec<_>=l.split(',').collect();if v.len()!=6{return Err(format!("invalid row {}",i+1).into());}p.push(Bar{time:v[0].parse()?,open:v[1].parse()?,high:v[2].parse()?,low:v[3].parse()?,close:v[4].parse()?,volume:v[5].parse()?}).map_err(|e|format!("row {}: {e:?}",i+1))?;}
 println!("signal_time,side,entry,stop,target,planned_net_rr,entered,closed,outcome,simulated_net_return");for r in &p.records{let s=r.signal;println!("{},{:?},{},{},{},{},{},{},{:?},{}",s.time,s.side,s.entry,s.stop,s.target,s.rr,r.entered.map(|x|x.to_string()).unwrap_or_default(),r.closed,r.outcome,r.net_return.map(|x|x.to_string()).unwrap_or_default());} eprintln!("unclosed_signal={:?}; historical results are simulated; funding not modeled",p.signal());Ok(())}
