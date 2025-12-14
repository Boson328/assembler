use std::{
    env,
    fs::File,
    io::{Read, Write},
    panic,
    sync::LazyLock,
};

use regex::Regex;

const JMP_LIST: [&str; 8] = ["", "JGT", "JEQ", "JGE", "JLT", "JNE", "JLE", "JMP"];
const C4_LIST: [&str; 22] = [
    "1", "-1", "A", "!A", "-A", "D+1", "A+1", "A-1", "D-A", "D|A", "M", "!M", "-M", "M+1", "M-1",
    "D-M", "D|M", "1+D", "1+A", "A|D", "1+M", "M|D",
];
const C2_LIST: [&str; 17] = [
    "1", "D", "!D", "-D", "D+1", "A+1", "D-1", "A-D", "D|A", "M+1", "M-D", "D|M", "1+D", "1+A",
    "A|D", "1+M", "M|D",
];
const C0_LIST: [&str; 20] = [
    "1", "!D", "!A", "-D", "-A", "D+1", "A+1", "D-A", "A-D", "D|A", "!M", "-M", "M+1", "D-M",
    "M-D", "D|M", "1+A", "A|D", "1+M", "M|D",
];
const DEFAULT_SYMBOLS: [(&str, u16); 23] = [
    ("R0", 0),
    ("R1", 1),
    ("R2", 2),
    ("R3", 3),
    ("R4", 4),
    ("R5", 5),
    ("R6", 6),
    ("R7", 7),
    ("R8", 8),
    ("R9", 9),
    ("R10", 10),
    ("R11", 11),
    ("R12", 12),
    ("R13", 13),
    ("R14", 14),
    ("R15", 15),
    ("SP", 0),
    ("LCL", 1),
    ("ARG", 2),
    ("THIS", 3),
    ("THAT", 4),
    ("SCREEN", 16384),
    ("KBD", 24576),
];

const COMMENT_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"//.*(?:\n|$)").unwrap());
const BLOCK_COMMENT_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)/\*.*?\*/").unwrap());
const LABEL_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\(([^)]*)\)").unwrap());

fn main() {
    let filename = env::args().nth(1).expect("ファイル名を入力してください");
    if !filename.ends_with(".asm") {
        panic!("asmファイルをいれてください");
    }
    let mut f = File::open(&filename).expect("file not found");
    let mut string_contents = String::new();
    f.read_to_string(&mut string_contents).expect("file error");

    let no_comments = delete_comments(&string_contents);

    let instructions: Vec<String> = {
        let mut current_line: u16 = 0;
        let mut symbol_list: Vec<(String, u16)> = DEFAULT_SYMBOLS
            .iter()
            .map(|(s, n)| (s.to_string(), *n))
            .collect();
        let mut using_address: Vec<u16> = vec![];
        let mut want_use_symbol: Vec<String> = vec![];

        let labeled_instructions: Vec<String> = no_comments
            .split("\n")
            .filter_map(|seq| {
                let ret = seq.trim().replace(" ", "");
                if ret == "" {
                    return None;
                }

                // ラベル宣言を処理する
                if let Some(label) = LABEL_RE.captures(seq) {
                    let symbol = label[1].to_string();
                    if symbol_list.iter().any(|x| x.0 == symbol) {
                        panic!("{} というラベル名はもう使われてまーす", symbol)
                    }
                    symbol_list.push((symbol, current_line));

                    return None;
                };

                current_line += 1;
                Some(ret)
            })
            .collect();

        labeled_instructions.iter().for_each(|instruction| {
            if instruction.chars().nth(0) == Some('@') {
                let symbol = instruction[1..].to_string();

                if symbol == "" {
                    panic!("@しか書かれてないけど、何をされてる方なの");
                }

                if let Ok(address) = symbol.parse::<u16>() {
                    using_address.push(address);
                } else if !symbol_list.iter().any(|x| x.0 == symbol)
                    && !want_use_symbol.iter().any(|x| *x == symbol)
                {
                    want_use_symbol.push(symbol);
                }
            }
        });

        want_use_symbol.into_iter().for_each(|symbol| {
            let usable_address: u16 = find_usable_address(&symbol_list, &using_address);

            symbol_list.push((symbol.clone(), usable_address));
        });

        labeled_instructions
            .into_iter()
            .map(|instruction| {
                if instruction.chars().nth(0) == Some('@') {
                    let symbol = &instruction[1..];

                    if let Ok(number) = symbol.parse::<u16>() {
                        format!("@{}", number)
                    } else if let Some(entry) = symbol_list.iter().find(|x| x.0 == symbol) {
                        format!("@{}", entry.1)
                    } else {
                        panic!("シンボル {} が見つかりません", symbol);
                    }
                } else {
                    instruction
                }
            })
            .collect()
    };

    let binarys: Vec<String> = instructions
        .into_iter()
        .filter_map(|seq| match seq.chars().nth(0) {
            Some('@') => Some(parse_a_instruction(&seq)),
            _ => Some(parse_c_instruction(&seq)),
        })
        .collect();

    let name = trim_asm_ext(&filename);
    let mut f = File::create(format!("{}.hack", name)).expect("file not found");
    f.write_all(binarys.join("\n").as_bytes()).expect("error");
}

fn find_usable_address(symbol_list: &Vec<(String, u16)>, using_address: &Vec<u16>) -> u16 {
    if let Some(num) = (16..=32767).find(|&num| {
        !symbol_list.iter().any(|x| x.1 == num) && !using_address.iter().any(|&x| x == num)
    }) {
        num
    } else {
        panic!("多分変数使いすぎ。もう場所ないよ");
    }
}

fn trim_asm_ext(filename: &str) -> String {
    let count = filename.chars().count();
    filename.chars().take(count - 4).collect()
}

fn delete_comments(seq: &str) -> String {
    let no_comments = COMMENT_RE.replace_all(&seq, "\n");
    BLOCK_COMMENT_RE.replace_all(&no_comments, "\n").to_string()
}

fn parse_a_instruction(seq: &str) -> String {
    let length = seq.len();

    if seq.len() < 2 {
        panic!("@の後にアドレス無い！アドレス無いですよ！！気付いて！！")
    }

    let address_str = &seq[1..length];
    let address: u16 = address_str.parse().expect("数字だけを入れてください");
    if address > 32767 {
        panic!("アドレスがデカすぎます！！！！")
    }
    format!("{:016b}", address)
}

fn parse_c_instruction(seq: &str) -> String {
    let mut remaining = seq;
    let dest: String = if let Some(x) = remaining.find("=") {
        let d = &remaining[..x];
        remaining = &remaining[x + 1..];
        let d0 = d.contains("M") as i8;
        let d1 = d.contains("D") as i8;
        let d2 = d.contains("A") as i8;

        format!("{}{}{}", d2, d1, d0)
    } else {
        "000".to_string()
    };

    let jmp: String = if let Some(x) = remaining.find(";") {
        let j = &remaining[x + 1..];
        remaining = &remaining[..x];

        match JMP_LIST.iter().position(|&x| x == j) {
            Some(x) => format!("{:03b}", x),
            None => {
                panic!("ジャンプ命令間違えてる！！間違えてますよ！！気付いて！！")
            }
        }
    } else {
        "000".to_string()
    };

    let c: &str = remaining;
    if c.len() <= 0 {
        panic!("計算命令が全くない");
    }
    let is_a = c.contains("A");
    let is_m = c.contains("M");

    if is_a && is_m {
        panic!("AとMは同時には使えません！！！");
    }

    let a = format!("{:b}", is_m as i8);

    // 明日此処から
    let c5 = !c.contains("D") as i8;
    let c4 = C4_LIST.contains(&c) as i8;
    let c3 = !(c.contains("A") || c.contains("M")) as i8;
    let c2 = C2_LIST.contains(&c) as i8;
    let c1 = (c == "0" || c == "1" || c == "-1" || c.contains("-") || c.contains("+")) as i8;
    let c0 = C0_LIST.contains(&c) as i8;

    let comp = format!("{:b}{:b}{:b}{:b}{:b}{:b}", c5, c4, c3, c2, c1, c0);

    format!("111{}{}{}{}", a, comp, dest, jmp)
}
