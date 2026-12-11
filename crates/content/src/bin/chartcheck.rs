//! Headless chart inspection and corpus validation. No SDL or audio device required.
use rhythm_content::{Simfile, difficulty::{Calculator, RATES, SKILLSETS, serialize_chart, CALC_VERSION, SERIALIZATION_VERSION}};
use std::path::{Path,PathBuf};
fn scan(dir:&Path,paths:&mut Vec<PathBuf>)->Result<(),String>{
    for e in std::fs::read_dir(dir).map_err(|e|format!("{}: {e}",dir.display()))? {
        let e=e.map_err(|e|e.to_string())?; let ty=e.file_type().map_err(|e|e.to_string())?;
        let p=e.path();
        if ty.is_dir(){scan(&p,paths)?;} else if ty.is_file() && p.extension().and_then(|v|v.to_str()).is_some_and(|s|s.eq_ignore_ascii_case("sm")||s.eq_ignore_ascii_case("ssc")){paths.push(p);}
    } Ok(())
}
const USAGE: &str = "usage: chartcheck list FILE | dump FILE INDEX | scan ROOT [MAX_FILES] | msd FILE INDEX [RATE|all] | msd-rows FILE INDEX | scan-msd ROOT [MAX_FILES]";
fn msd_line(rate:f32, scores:[f32;8])->String {
    format!("{rate:.3}\t{}",scores.iter().map(|v|format!("{v:.8}")).collect::<Vec<_>>().join("\t"))
}
fn run()->Result<(),String>{
    let mut args=std::env::args_os().skip(1);
    let cmd=args.next().ok_or(USAGE)?;
    let path=PathBuf::from(args.next().ok_or("missing file/root")?);
    match cmd.to_str(){
        Some("list")=>{for c in Simfile::open(&path)?.charts()?{println!("{}\t{}\t{}\t{}",c.index,c.difficulty,c.meter,c.description);}},
        Some("dump")=>{let index=args.next().ok_or("missing index")?.to_string_lossy().parse::<usize>().map_err(|_|"invalid index")?;let c=Simfile::open(&path)?.compile(index)?;
            println!("row\tlane\tkind\thit_us\ttail_row\tend_us\tjudgable\tkeysound_index");
            for n in c.chart.notes(){println!("{}\t{}\t{:?}\t{}\t{}\t{}\t{}\t{}",n.row,n.lane,n.kind,n.hit_us,n.tail_row.map(|v|v.to_string()).unwrap_or_default(),n.end_us.map(|v|v.to_string()).unwrap_or_default(),n.judgable,n.keysound_index.map(|v|v.to_string()).unwrap_or_default());}
        },
        Some("msd") | Some("msd-rows")=>{
            let index=args.next().ok_or("missing index")?.to_string_lossy().parse::<usize>().map_err(|_|"invalid index")?;
            let c=Simfile::open(&path)?.compile(index)?;
            let rows=serialize_chart(&c)?;
            if cmd.to_str()==Some("msd-rows") {
                if args.next().is_some(){return Err(USAGE.into());}
                println!("row\tmask\tseconds");
                for row in rows {println!("{}\t{}\t{}",row.row,row.mask,row.seconds);}
            } else {
                let rate=args.next().map(|v|v.to_string_lossy().into_owned()).unwrap_or_else(||"1.0".into());
                if args.next().is_some(){return Err(USAGE.into());}
                let start=std::time::Instant::now();
                let table=Calculator::new()?.calculate_rows(&rows)?;
                eprintln!("MinaCalc v{CALC_VERSION} serialization={SERIALIZATION_VERSION} rows={} elapsed_ms={:.3}",rows.len(),start.elapsed().as_secs_f64()*1000.0);
                println!("rate\t{}",SKILLSETS.join("\t"));
                if rate=="all" {for (r,scores) in RATES.into_iter().zip(table.rates){println!("{}",msd_line(r,scores));}}
                else {let r=rate.parse::<f32>().map_err(|_|"invalid rate")?;println!("{}",msd_line(r,table.at_rate(r)?));}
            }
        },
        Some("scan-msd")=>{
            let limit=args.next().map(|v|v.to_string_lossy().parse::<usize>().map_err(|_|"invalid max files")).transpose()?.unwrap_or(50);
            if args.next().is_some(){return Err(USAGE.into());}
            let mut paths=Vec::new();scan(&path,&mut paths)?;paths.sort();
            let calc=Calculator::new()?;let start=std::time::Instant::now();
            let(mut files,mut charts,mut ok,mut errors,mut zero,mut skipped)=(0,0,0,0,0,0);
            println!("path\tchart\trate\t{}",SKILLSETS.join("\t"));
            for p in paths.into_iter().take(limit){
                files+=1;
                let f=match Simfile::open(&p){Ok(f)=>f,Err(e)=>{errors+=1;eprintln!("FAIL\t{}\t{e}",p.display());continue;}};
                let infos=match f.charts(){Ok(c)=>c,Err(e)=>{errors+=1;eprintln!("FAIL\t{}\t{e}",p.display());continue;}};
                if infos.is_empty(){skipped+=1;continue;}
                for i in infos{charts+=1;match f.compile(i.index).and_then(|c|calc.calculate(&c)){
                    Ok(t)=>{ok+=1;let scores=t.rates[3];if scores.iter().all(|v|*v==0.0){zero+=1;}println!("{}\t{}\t{}",p.display(),i.index,msd_line(1.0,scores));},
                    Err(e)=>{errors+=1;eprintln!("FAIL\t{}\t{}\t{e}",p.display(),i.index);}
                }}
            }
            eprintln!("MinaCalc v{CALC_VERSION} files={files} charts={charts} ok={ok} errors={errors} zero_at_1x={zero} skipped_non4k={skipped} elapsed_s={:.3}",start.elapsed().as_secs_f64());
            if errors>0{return Err("corpus had MSD errors".into());}
        },
        Some("scan")=>{let limit=args.next().map(|v|v.to_string_lossy().parse::<usize>().map_err(|_|"invalid max files")).transpose()?.unwrap_or(usize::MAX);let mut paths=Vec::new();scan(&path,&mut paths)?;paths.sort(); let mut files=0;let mut charts=0;let mut ok=0;let mut errors=0;let mut skipped=0; let start=std::time::Instant::now();
            for p in paths.into_iter().take(limit){files+=1;let f=match Simfile::open(&p){Ok(f)=>f,Err(e)=>{errors+=1;eprintln!("FAIL\t{}\t{e}",p.display());continue;}};let infos=match f.charts(){Ok(c)=>c,Err(e)=>{errors+=1;eprintln!("FAIL\t{}\t{e}",p.display());continue;}};if infos.is_empty(){skipped+=1;continue;}
                for i in infos{charts+=1;match f.compile(i.index){Ok(c)=>{ok+=1;println!("OK\t{}\t{}\t{}\t{}",p.display(),i.index,c.chart.notes().len(),c.chart.notes().last().map(|n|n.end_us.unwrap_or(n.hit_us)).unwrap_or(0));},Err(e)=>{errors+=1;eprintln!("FAIL\t{}\t{}\t{e}",p.display(),i.index);}}}
            } eprintln!("files={files} charts={charts} ok={ok} errors={errors} skipped_non4k={skipped} elapsed_s={:.3}",start.elapsed().as_secs_f64());if errors>0{return Err("corpus had compile errors".into());}
        },
        _=>return Err(USAGE.into()),
    } Ok(())
}
fn main(){if let Err(e)=run(){eprintln!("chartcheck: {e}");std::process::exit(1);}}
