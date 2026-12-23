// Native 320 × 240 preview. Glyph metrics and the packed LVGL masks are
// shared with firmware 0.5.3. See licenses/clock-preview-fonts.txt.
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Deserialize;
use std::{collections::HashMap, io::Read, sync::OnceLock};

#[derive(Default, Deserialize)]
#[serde(default)]
struct Font {
    line_height: i32,
    base_line: i32,
    bpp: usize,
    glyphs: HashMap<u8, [i32; 6]>,
    bitmap: String,
    kern_left: Vec<usize>,
    kern_right: Vec<usize>,
    kern_right_count: usize,
    kern_values: Vec<i32>,
    kern_scale: i32,
    #[serde(skip)]
    data: Vec<u8>,
}
fn font(id: i32) -> &'static Font {
    static F: OnceLock<HashMap<String, Font>> = OnceLock::new();
    let fonts = F.get_or_init(|| {
        let packed = STANDARD
            .decode(include_str!("../fonts.zlib.b64").trim())
            .unwrap();
        let mut json = Vec::new();
        flate2::read::ZlibDecoder::new(packed.as_slice())
            .read_to_end(&mut json)
            .unwrap();
        let mut f: HashMap<String, Font> = serde_json::from_slice(&json).unwrap();
        for v in f.values_mut() {
            v.data = STANDARD.decode(&v.bitmap).unwrap()
        }
        f
    });
    &fonts[&if id == 90 {
        "dseg90".to_owned()
    } else {
        id.to_string()
    }]
}
struct Canvas {
    pixels: Vec<u8>,
    offset: (i32, i32),
}
fn rgb(c: u32) -> [u8; 3] {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8]
}
impl Canvas {
    fn point(&mut self, x: i32, y: i32, c: u32, a: u32) {
        let (x, y) = (x + self.offset.0, y + self.offset.1);
        if !(0..320).contains(&x) || !(0..240).contains(&y) {
            return;
        }
        let n = (y * 320 + x) as usize * 3;
        for (p, t) in self.pixels[n..n + 3].iter_mut().zip(rgb(c)) {
            *p = ((t as u32 * a + *p as u32 * (255 - a) + 127) / 255) as u8
        }
    }
    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, c: u32) {
        for j in 0..h {
            for i in 0..w {
                let dx = (r - 1 - i.min(w - 1 - i)).max(0);
                let dy = (r - 1 - j.min(h - 1 - j)).max(0);
                if dx * dx + dy * dy <= r * r {
                    self.point(x + i, y + j, c, 255)
                }
            }
        }
    }
    fn line(&mut self, x: i32, y: i32, u: i32, v: i32, width: i32, c: u32) {
        let n = (u - x).abs().max((v - y).abs()).max(1);
        for i in 0..=n {
            self.rect(
                x + i * (u - x) / n - width / 2,
                y + i * (v - y) / n - width / 2,
                width,
                width,
                width / 2,
                c,
            )
        }
    }
    // Alignment code uses horizontal and vertical anchors in half-extents.
    fn text(
        &mut self,
        s: &str,
        size: i32,
        c: u32,
        (x, y): (i32, i32),
        anchor: (i32, i32),
        spacing: i32,
    ) {
        let f = font(size);
        let mut pen = 0;
        let mut glyphs = vec![];
        for (i, ch) in s.bytes().enumerate() {
            let Some(&g) = f.glyphs.get(&ch) else {
                continue;
            };
            glyphs.push((pen, g));
            let mut adv = g[1];
            if let Some(next) = s.as_bytes().get(i + 1) {
                if let (Some(&l), Some(&r)) = (
                    f.kern_left.get(ch as usize - 31),
                    f.kern_right.get(*next as usize - 31),
                ) {
                    if l > 0 && r > 0 {
                        adv += (f.kern_values[(l - 1) * f.kern_right_count + r - 1] * f.kern_scale)
                            >> 4
                    }
                }
            }
            pen += ((adv + 8) >> 4) + spacing
        }
        let width = pen - spacing;
        let left = x - if anchor.0 == 3 {
            (width + 1) / 2
        } else {
            width * anchor.0 / 2
        };
        let top = y - f.line_height * anchor.1 / 2;
        for (start, [offset, _, w, h, ox, oy]) in glyphs {
            let mask = (1u32 << f.bpp) - 1;
            for j in 0..h {
                for i in 0..w {
                    let bit = (j * w + i) as usize * f.bpp;
                    let v =
                        (f.data[offset as usize + bit / 8] >> (8 - f.bpp - bit % 8)) as u32 & mask;
                    if v != 0 {
                        self.point(
                            left + start + ox + i,
                            top + f.line_height - f.base_line - h - oy + j,
                            c,
                            v * 255 / mask,
                        )
                    }
                }
            }
        }
    }
    fn center(&mut self, s: &str, size: i32, c: u32, x: i32, y: i32) {
        self.text(s, size, c, (x, y), (1, 1), 0)
    }
    fn art(&mut self, s: &str, size: i32, c: u32, x: i32, y: i32) {
        self.text(s, size, c, (x, y), (3, 0), 0)
    }
}
pub fn render(style: usize, h: i32, m: i32, s: i32) -> Vec<u8> {
    let bg = [
        0x000000, 0x141218, 0x0B0B0D, 0x090B10, 0x080D19, 0x0A1015, 0x030A05, 0x17211C, 0x100C08,
        0x10171D, 0x090E29, 0x060806, 0x111820, 0x090F14, 0x080F19, 0x101018,
    ];
    let mut a = Canvas {
        pixels: rgb(bg[style]).repeat(320 * 240),
        offset: (0, 0),
    };
    let hm = format!("{h:02}:{m:02}");
    let time = format!("{hm}:{s:02}");
    let d = [h / 10, h % 10, m / 10, m % 10, s / 10, s % 10];
    if style >= 8 {
        a.text(
            [
                "NIXIE",
                "WORD CLOCK",
                "PIXEL ART",
                "DOT MATRIX",
                "CLOCKCLOCK",
                "BARCODE",
                "POLYGON",
                "MATH CLOCK",
            ][style - 8],
            12,
            0x9ab2ca,
            (160, 12),
            (1, 0),
            0,
        );
        a.text(
            &format!("{time} / 24H"),
            14,
            0xa0b7c7,
            (160, 228),
            (1, 2),
            0,
        );
        a.offset = (16, 42)
    }
    match style{
 0=>{a.center(&format!("{h:02}"),90,0x06b6d4,75,118);if s%2==0{a.center(":",90,0x06b6d4,160,113)}
 a.center(&format!("{m:02}"),90,0x06b6d4,245,118);a.text("VuNMix Studio",12,0xcbc4d2,(160,232),(1,2),0)}
 1=>{a.text(&hm,90,0xf5f7fa,(160,104),(1,1),2);a.center(&format!("SECONDS  {s:02}"),16,0x8c939d,160,178);a.text("VUNMIX  /  CLOCK",10,0x06b6d4,(160,16),(1,0),2)}
 2=>{for (x,v) in [(8,h),(164,m)]{a.rect(x,53,148,126,12,0x303035);a.rect(x+1,54,146,124,11,0x1b1b1e);a.center(&format!("{v:02}"),90,0xf4f4f4,x+74,116);a.rect(x+3,115,142,2,0,0x08080a)}
 a.center(":",36,0x73737a,160,115);a.text(&format!("SECONDS  {s:02}"),12,0x8b8b92,(160,228),(1,2),0)}
 3=>{
 a.rect(68,24,184,184,92,0x2d333b);a.rect(69,25,182,182,91,0x11141a);
 for t in 0..60{let r=((t*3600/59)as f64/10.+270.).to_radians();
 let x=|n:f64|160+(r.cos()*n)as i32;let y=|n:f64|116+(r.sin()*n)as i32;
 if t%5==0{a.center(&(t*60/59).to_string(),14,0xfafafa,x(56.),y(56.));a.line(x(64.),y(64.),x(75.),y(75.),3,0xd8dee9)}
 else{a.line(x(68.),y(68.),x(75.),y(75.),2,0x59616c)}}
 for (v,len,c,w) in [(h%12*5+m/12,33.,0xf5f7fa,6),(m,47.,0x06b6d4,4),(s,55.,0xff5b67,2)]{let r=((v*6+270)as f64).to_radians();a.line(160,116,160+(len*r.cos())as i32,116+(len*r.sin())as i32,w,c)}
 a.rect(153,109,15,15,8,0xfafafa);a.text("VUNMIX  ANALOG",10,0x7d8590,(160,233),(1,2),2)}
 4=>{for y in -94..94{for x in -94..94{let r=x*x+y*y;if (87*87..94*94).contains(&r){
 let angle=((y as f64).atan2(x as f64).to_degrees()+450.)%360.;
 a.point(160+x,120+y,if angle<(s*6)as f64{0x78b9ff}else{0x202b43},255)
 }}}
 a.center(&hm,36,0xeef5ff,160,112);a.center(&format!("{s:02}"),16,0x78b9ff,160,152);a.text("ORBIT",10,0x6c819d,(160,7),(1,0),0);a.text("VUNMIX / 24H",10,0x6c819d,(160,233),(1,2),0)}
 5=>{for (x,label,v,c) in [(82,"HOUR",h,0x70d6ff),(160,"MIN",m,0xbd9aff),(238,"SEC",s,0x7de6b5)]{
 a.text(label,12,c,(x,27),(1,0),0);
 for j in 0..6{a.rect(x-8,57+j*22,16,16,8,c);if v&(1<<(5-j))==0{a.rect(x-7,58+j*22,14,14,7,0x18232d)}}
 a.text(&format!("{v:02}"),20,c,(x,190),(1,0),0)}
 for j in 0..6{a.text(&(1i32<<(5-j)).to_string(),10,0x536673,(20,60+j*22),(0,0),0)}
 a.text("BINARY / VUNMIX",10,0x536673,(160,234),(1,2),0)}
 6=>{a.text("VUNMIX / TERMINAL",12,0x4a9964,(18,20),(0,0),0);a.text("> clock --24h",16,0x88b696,(18,60),(0,0),0);
 a.text(&time,36,0x83ffa5,(18,118),(0,1),0);a.text(if s%2==0{"> standby _"}else{"> standby  "},14,0x4a9964,(18,159),(0,0),0);a.text("LOCAL TIME / 24H",10,0x357048,(18,223),(0,2),0)}
 7=>{a.text("VUNMIX / RETRO LCD",12,0xb7c4ac,(160,18),(1,0),0);
 a.rect(16,54,288,132,8,0x64775a);a.rect(19,57,282,126,5,0xb4c99a);a.text("24H",10,0x536246,(289,66),(2,0),0);
 a.text(&hm,36,0x263a25,(160,114),(1,1),4);a.text(&format!("SEC {s:02}"),14,0x536246,(160,168),(1,2),0);a.text("QUARTZ / DIGITAL",10,0x879b81,(160,222),(1,2),0)}
 8=>for i in 0..4{let x=i*72+3;a.rect(x,8,66,122,24,0x503321);a.rect(x+2,10,62,118,22,0x1e1712);a.rect(x+8,22,3,80,1,0x4c3527);
 a.art("8",36,0x42241a,x+33,44);a.art(&d[i as usize].to_string(),36,0xff973b,x+33,44);a.rect(x+2,127,62,12,3,0x72604b)}
 9=>for (i,w) in "IT IS|ZERO|ONE|TWO|THREE|FOUR|FIVE|SIX|SEVEN|EIGHT|NINE|TEN|ELEVEN|TWELVE|THIRTEEN|FOURTEEN|FIFTEEN|SIXTEEN|SEVENTEEN|EIGHTEEN|NINETEEN|TWENTY|THIRTY|FORTY|FIFTY|HOURS|MINUTES".split('|').enumerate(){
 let i=i as i32;let on=|v:i32|if v<20{i==v+1}else{i==19+v/10||v%10!=0&&i==v%10+1};
 a.art(w,12,match i{0=>0xeaf0f6,25=>0x78caff,26=>0xf2bb71,_ if on(h)&&on(m)=>0xffffff,_ if on(h)=>0x78caff,_ if on(m)=>0xf2bb71,_=>0x293744},i%3*96+48,i/3*17)}
 10|11=>{
 let r=if style==11{4}else{0};
 for i in 0..4{for y in 0..7{for x in 0..5{let on=DIGITS[d[i as usize]as usize][y as usize]&(1<<(4-x))!=0;
 a.rect(14+i*60+if i>=2{20}else{0}+x*10,32+y*10,8,8,r,if !on{0x182029}else if r==0{0x81d4ff}else{0xffaf47})}}}
 for y in [52,82]{a.rect(139,y,8,8,r,0xe9b670)}
 if r==0{for i in 0..18{let h=10+i*7%22;a.rect(i*16,156-h,14,h,0,if i%2==0{0x172a4f}else{0x223b68});a.rect(i*16+5,160-h,3,3,0,0xf3d68c)}}
 }
 12=>for i in 0..4{for j in 0..6{
 let x=35+i*62+j%2*28;let y=33+j/2*42;a.rect(x-13,y-13,26,26,13,0x24313b);a.rect(x-11,y-11,22,22,11,0x101820);
 let p=HANDS[d[i as usize]as usize][j as usize];
 for q in [p/5,p%5]{a.line(x,y,x+[0,10,0,-10,-7][q],y+[-10,0,10,0,7][q],3,if q==4{0x35414c}else{0xe3eaf2})}
 }}
 13=>{for i in 0..24{let bit=d[i as usize/4]>>(3-i%4)&1;a.rect(12+i*11,8,if bit==0{3}else{7},99,0,0xdcecf3)}a.art(&time,20,0x79cbd6,144,119)}
 14=>{
 let dx=[-7,0,7,7,0,-7];let dy=[-4,-8,-4,4,8,4];
 for i in 0..12{
 let x=[144,178,204,214,204,178,144,110,84,74,84,110][i];let y=[12,20,44,78,112,136,144,136,112,78,44,20][i];
 let active=i==h as usize%12;
 for j in 0..6{let k=(j+1)%6;a.line(x+dx[j],y+dy[j],x+dx[k],y+dy[k],if active{3}else{1},if active{0x71e8dc}else{0x344656})}}
 a.art(&format!("{m:02}"),36,0xdfecfa,144,59);
 for j in 0..6{let x=113+j*12;let c=if j==m/10{0xb59eff}else{0x344656};a.line(x,110,x+4,102,2,c);a.line(x+4,102,x+8,110,2,c);a.line(x+8,110,x,110,2,c)}}
 _=>for (y,t,v,c) in [(0,"HOURS",h,0xb3b9ff),(78,"MINUTES",m,0xefc589)]{
 a.art(t,12,0x7e85a6,144,y);let f=if v%2==0{format!("{} x 2",v/2)}else{format!("{} - 7",v+7)};a.art(&f,36,c,144,y+21)}
 }
    a.pixels
}
const DIGITS: [[i32; 7]; 10] = [
    [14, 17, 19, 21, 25, 17, 14],
    [4, 12, 4, 4, 4, 4, 14],
    [14, 17, 1, 2, 4, 8, 31],
    [30, 1, 1, 14, 1, 1, 30],
    [2, 6, 10, 18, 31, 2, 2],
    [31, 16, 16, 30, 1, 1, 30],
    [14, 16, 16, 30, 17, 17, 14],
    [31, 1, 2, 4, 8, 8, 8],
    [14, 17, 17, 14, 17, 17, 14],
    [14, 17, 17, 15, 1, 1, 14],
];
const HANDS: [[usize; 6]; 10] = [
    [7, 17, 2, 2, 1, 3],
    [24, 2, 24, 2, 24, 2],
    [6, 17, 11, 3, 1, 18],
    [6, 17, 6, 17, 6, 3],
    [2, 2, 1, 17, 24, 2],
    [7, 18, 1, 17, 6, 3],
    [7, 18, 7, 17, 1, 3],
    [6, 17, 24, 2, 24, 2],
    [7, 17, 1, 3, 1, 3],
    [7, 17, 1, 17, 6, 3],
];
#[test]
fn all_clock_previews() {
    let out = std::env::var_os("VUNMIX_PREVIEWS").map(std::path::PathBuf::from);
    for (h, m, s) in [(0, 0, 0), (10, 24, 36), (17, 59, 1), (23, 59, 59)] {
        for id in 0..16 {
            let img = render(id, h, m, s);
            assert_eq!(img.len(), 320 * 240 * 3);
            assert!(img.iter().any(|p| *p > 128));
            if let Some(dir) = &out {
                std::fs::create_dir_all(dir).unwrap();
                image::save_buffer(
                    dir.join(format!("{id}-{h}-{m}-{s}.png")),
                    &img,
                    320,
                    240,
                    image::ColorType::Rgb8,
                )
                .unwrap()
            }
        }
    }
}
