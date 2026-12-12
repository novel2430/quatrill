//! Bounded, cancellable FFmpeg background decoder. No audio or SDL work here.
use std::{io::{BufRead, BufReader, Read}, path::PathBuf, process::{Command, Stdio}, sync::{Arc, atomic::{AtomicBool, Ordering}, mpsc::{self, Receiver, TryRecvError}}, thread, time::Duration};

pub const FPS:f64=30.0;
pub const QUEUE:usize=3;
const MAX_W:usize=960;
const MAX_H:usize=540;
// Normalize source PTS and resample by timestamp, not by original frame index.
// PAM has per-frame dimensions; its CFR presentation time is index / FPS.
const SCALE:&str="scale=w='max(1,trunc(iw*if(gt(sar,0),sar,1)*min(1,min(960/(iw*if(gt(sar,0),sar,1)),540/ih))))':h='max(1,trunc(ih*min(1,min(960/(iw*if(gt(sar,0),sar,1)),540/ih))))',setsar=1";
const VIDEO_FILTER:&str="setpts=PTS-STARTPTS,fps=30:start_time=0,scale=w='max(1,trunc(iw*if(gt(sar,0),sar,1)*min(1,min(960/(iw*if(gt(sar,0),sar,1)),540/ih))))':h='max(1,trunc(ih*min(1,min(960/(iw*if(gt(sar,0),sar,1)),540/ih))))',setsar=1";
pub struct Frame {pub width:u32,pub height:u32,pub rgba:Vec<u8>,pub pts:f64}

pub struct Decoder {rx:Receiver<Result<Frame,String>>,cancel:Arc<AtomicBool>}
impl Decoder {
    pub fn start(path:PathBuf,movie:bool,repeat:bool)->Self{
        let (tx,rx)=mpsc::sync_channel(QUEUE);
        let cancel=Arc::new(AtomicBool::new(false));let stop=cancel.clone();
        thread::spawn(move||{
            if stop.load(Ordering::Relaxed){return;}
            let mut cmd=Command::new("ffmpeg");
            cmd.args(["-nostdin","-hide_banner","-v","error","-threads","2","-filter_threads","1"]);
            if movie&&repeat{cmd.args(["-stream_loop","-1"]);}
            cmd.arg("-i").arg(path).args(["-map","0:v:0","-an","-sn","-dn","-vf",if movie{VIDEO_FILTER}else{SCALE}]);
            if !movie{cmd.args(["-frames:v","1"]);}
            let mut child=match cmd.args(["-pix_fmt","rgba","-c:v","pam","-threads","1","-fps_mode","passthrough","-f","image2pipe","pipe:1"]).stdout(Stdio::piped()).stderr(Stdio::null()).spawn(){Ok(c)=>c,Err(e)=>{let _=tx.send(Err(format!("start ffmpeg: {e}")));return;}};
            let stdout=child.stdout.take().expect("piped stdout");let frames=tx.clone();
            let reader=thread::spawn(move||{
                let mut input=BufReader::new(stdout);let mut index=0u64;
                loop {match read_frame(&mut input,index as f64/FPS){
                    Ok(Some(frame))=>{if frames.send(Ok(frame)).is_err(){return Ok(index);}index+=1;},
                    Ok(None)=>return Ok(index),Err(e)=>return Err(e),
                }}
            });
            // Reader can block on pipe IO or the bounded channel; this supervisor
            // can always kill/reap FFmpeg after the consumer drops the Decoder.
            let status=loop{
                if stop.load(Ordering::Relaxed){let _=child.kill();break child.wait();}
                match child.try_wait(){Ok(Some(s))=>break Ok(s),Ok(None)=>thread::sleep(Duration::from_millis(10)),Err(e)=>{let _=child.kill();let _=child.wait();break Err(e);}}
            };
            let read=reader.join();
            if stop.load(Ordering::Relaxed){return;}
            let error=match (status,read){(Ok(s),Ok(Ok(n))) if s.success()&&n>0=>None,(Ok(s),Ok(Ok(_)))=>Some(format!("ffmpeg failed or empty: {s}")),(_,Ok(Err(e)))=>Some(e),(Err(e),_)=>Some(e.to_string()),_=>Some("background reader failed".into())};
            if let Some(e)=error{let _=tx.send(Err(e));}
        });
        Self{rx,cancel}
    }
    pub fn try_recv(&self)->Result<Result<Frame,String>,TryRecvError>{self.rx.try_recv()}
}
impl Drop for Decoder {fn drop(&mut self){self.cancel.store(true,Ordering::Relaxed);}}

fn read_frame(input:&mut impl BufRead,pts:f64)->Result<Option<Frame>,String>{
    let mut header=Vec::with_capacity(128);
    // Limit header length even if a malformed stream has no newline.
    loop {
        let n=(&mut *input).take((512-header.len()) as u64).read_until(b'\n',&mut header).map_err(|e|e.to_string())?;
        if n==0{return if header.is_empty(){Ok(None)}else{Err("incomplete PAM header".into())};}
        if header.ends_with(b"ENDHDR\n"){break;}
        if header.len()>=512{return Err("oversized PAM header".into());}
    }
    let text=std::str::from_utf8(&header).map_err(|e|e.to_string())?;let mut lines=text.lines();
    if lines.next()!=Some("P7"){return Err("invalid PAM magic".into());}
    let (mut w,mut h,mut depth,mut max)=(0usize,0usize,0usize,0usize);
    for line in lines{let mut f=line.split_whitespace();let value=match f.next(){Some("WIDTH")=>&mut w,Some("HEIGHT")=>&mut h,Some("DEPTH")=>&mut depth,Some("MAXVAL")=>&mut max,_=>continue};*value=f.next().and_then(|v|v.parse().ok()).ok_or("invalid PAM field")?;}
    if w==0||h==0||w>MAX_W||h>MAX_H||depth!=4||max!=255{return Err("invalid background frame dimensions or format".into());}
    let mut rgba=vec![0;w*h*4];input.read_exact(&mut rgba).map_err(|e|e.to_string())?;
    Ok(Some(Frame{width:w as u32,height:h as u32,rgba,pts}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn frame_header_and_bounds(){let mut bytes=b"P7\nWIDTH 2\nHEIGHT 1\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n".to_vec();bytes.extend_from_slice(&[0;8]);let mut reader=std::io::Cursor::new(bytes);let f=read_frame(&mut reader,0.25).unwrap().unwrap();assert_eq!((f.width,f.height,f.pts),(2,1,0.25));assert!(read_frame(&mut reader,0.3).unwrap().is_none());let mut bad=std::io::Cursor::new(b"P7\nWIDTH 9999\nHEIGHT 1\nDEPTH 4\nMAXVAL 255\nENDHDR\n");assert!(read_frame(&mut bad,0.).is_err());}
}
