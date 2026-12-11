//! Headless chart inspection and corpus validation. No SDL or audio device required.
use rhythm_content::Simfile;
use std::path::{Path,PathBuf};
fn scan(dir:&Path,paths:&mut Vec<PathBuf>)->Result<(),String>{
    for e in std::fs::read_dir(dir).map_err(|e|format!("{}: {e}",dir.display()))? {
        let e=e.map_err(|e|e.to_string())?; let ty=e.file_type().map_err(|e|e.to_string())?;
        let p=e.path();
        if ty.is_dir(){scan(&p,paths)?;} else if ty.is_file() && p.extension().and_then(|v|v.to_str()).is_some_and(|s|s.eq_ignore_ascii_case("sm")||s.eq_ignore_ascii_case("ssc")){paths.push(p);}
    } Ok(())
}
fn run()->Result<(),String>{
    let mut args=std::env::args_os().skip(1);
    let cmd=args.next().ok_or("usage: chartcheck list FILE | dump FILE INDEX | scan ROOT [MAX_FILES]")?;
    let path=PathBuf::from(args.next().ok_or("missing file/root")?);
    match cmd.to_str(){
        Some("list")=>{for c in Simfile::open(&path)?.charts()?{println!("{}\t{}\t{}\t{}",c.index,c.difficulty,c.meter,c.description);}},
        Some("dump")=>{let index=args.next().ok_or("missing index")?.to_string_lossy().parse::<usize>().map_err(|_|"invalid index")?;let c=Simfile::open(&path)?.compile(index)?;
            println!("row\tlane\tkind\thit_us\ttail_row\tend_us\tjudgable\tkeysound_index");
            for n in c.chart.notes(){println!("{}\t{}\t{:?}\t{}\t{}\t{}\t{}\t{}",n.row,n.lane,n.kind,n.hit_us,n.tail_row.map(|v|v.to_string()).unwrap_or_default(),n.end_us.map(|v|v.to_string()).unwrap_or_default(),n.judgable,n.keysound_index.map(|v|v.to_string()).unwrap_or_default());}
        },
        Some("scan")=>{let limit=args.next().map(|v|v.to_string_lossy().parse::<usize>().map_err(|_|"invalid max files")).transpose()?.unwrap_or(usize::MAX);let mut paths=Vec::new();scan(&path,&mut paths)?;paths.sort(); let mut files=0;let mut charts=0;let mut ok=0;let mut errors=0;let mut skipped=0; let start=std::time::Instant::now();
            for p in paths.into_iter().take(limit){files+=1;let f=match Simfile::open(&p){Ok(f)=>f,Err(e)=>{errors+=1;eprintln!("FAIL\t{}\t{e}",p.display());continue;}};let infos=match f.charts(){Ok(c)=>c,Err(e)=>{errors+=1;eprintln!("FAIL\t{}\t{e}",p.display());continue;}};if infos.is_empty(){skipped+=1;continue;}
                for i in infos{charts+=1;match f.compile(i.index){Ok(c)=>{ok+=1;println!("OK\t{}\t{}\t{}\t{}",p.display(),i.index,c.chart.notes().len(),c.chart.notes().last().map(|n|n.end_us.unwrap_or(n.hit_us)).unwrap_or(0));},Err(e)=>{errors+=1;eprintln!("FAIL\t{}\t{}\t{e}",p.display(),i.index);}}}
            } eprintln!("files={files} charts={charts} ok={ok} errors={errors} skipped_non4k={skipped} elapsed_s={:.3}",start.elapsed().as_secs_f64());if errors>0{return Err("corpus had compile errors".into());}
        },
        _=>return Err("usage: chartcheck list FILE | dump FILE INDEX | scan ROOT [MAX_FILES]".into()),
    } Ok(())
}
fn main(){if let Err(e)=run(){eprintln!("chartcheck: {e}");std::process::exit(1);}}
