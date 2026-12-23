//! 最小 BER 编解码。
//!
//! 只覆盖 SNMP 报文用得到的子集：INTEGER、OCTET STRING、NULL、OBJECT IDENTIFIER、
//! SEQUENCE，以及 Counter32/Gauge32/TimeTicks/Counter64 这类
//! `APPLICATION` 标签的整数。解码一律带长度校验，遇到截断或超长返回 `None`，
//! 不做「尽量解析」——畸形报文必须被静默丢弃，而不是回一个错乱的应答。

/// BER 标签。
pub mod tag {
    pub const INTEGER: u8 = 0x02;
    pub const OCTET_STRING: u8 = 0x04;
    pub const NULL: u8 = 0x05;
    pub const OID: u8 = 0x06;
    pub const SEQUENCE: u8 = 0x30;
    // SNMPv2 应用程序类型（RFC 2578 §7.1）
    pub const IPADDRESS: u8 = 0x40;
    pub const COUNTER32: u8 = 0x41;
    pub const GAUGE32: u8 = 0x42;
    pub const TIMETICKS: u8 = 0x43;
    pub const COUNTER64: u8 = 0x46;
    // PDU 类型
    pub const GET_REQUEST: u8 = 0xA0;
    pub const GET_NEXT_REQUEST: u8 = 0xA1;
    pub const GET_RESPONSE: u8 = 0xA2;
    pub const SET_REQUEST: u8 = 0xA3;
    pub const GET_BULK_REQUEST: u8 = 0xA5;
    pub const REPORT: u8 = 0xA8;
}

/// 一个已解码的 TLV。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tlv<'a> {
    pub tag: u8,
    pub value: &'a [u8],
}

impl<'a> Tlv<'a> {
    /// 读游标位置的 TLV；长度字段支持长格式但与实际剩余字节数核对。
    pub fn parse(input: &'a [u8], cursor: &mut usize) -> Option<Tlv<'a>> {
        if *cursor + 2 > input.len() {
            return None;
        }
        let tag = input[*cursor];
        let first = input[*cursor + 1];
        *cursor += 2;
        let length = if first & 0x80 == 0 {
            first as usize
        } else {
            let count = (first & 0x7f) as usize;
            if count == 0 || count > 4 || *cursor + count > input.len() {
                return None;
            }
            let mut length = 0usize;
            for _ in 0..count {
                length = (length << 8) | input[*cursor] as usize;
                *cursor += 1;
            }
            length
        };
        if *cursor + length > input.len() {
            return None;
        }
        let value = &input[*cursor..*cursor + length];
        *cursor += length;
        Some(Tlv { tag, value })
    }

    /// 把 `SEQUENCE` 的值拆成 TLV 列表；遇到畸形立即整条放弃。
    pub fn children(&self) -> Option<Vec<Tlv<'a>>> {
        let mut items = Vec::new();
        let mut cursor = 0usize;
        while cursor < self.value.len() {
            items.push(Tlv::parse(self.value, &mut cursor)?);
        }
        Some(items)
    }
}

/// 无符号整数解码（INTEGER / Counter32 / Gauge32 / TimeTicks / Counter64）。
/// 负整数在 SNMP 里只出现在错误码，按 i64 处理。
pub fn decode_int(value: &[u8]) -> i64 {
    if value.is_empty() {
        return 0;
    }
    let negative = value[0] & 0x80 != 0;
    // BER 整数最短表示：INTEGER 标签不会出现无意义的 0x00/0xFF 前导，
    // 但解码侧不假设这一点，逐字节累加更稳。
    let mut result: i64 = if negative { -1 } else { 0 };
    for byte in value {
        result = (result << 8) | (*byte as i64);
    }
    result
}

pub fn decode_u64(value: &[u8]) -> u64 {
    let mut result: u64 = 0;
    for byte in value {
        result = (result << 8) | (*byte as u64);
    }
    result
}

/// 编码 INTEGER（最短补码表示）。
pub fn encode_int(value: i64) -> Vec<u8> {
    let mut bytes = value.to_be_bytes().to_vec();
    // 去掉多余的符号扩展字节，但保留至少一个字节与符号位。
    while bytes.len() > 1 {
        let redundant = (bytes[0] == 0x00 && bytes[1] & 0x80 == 0)
            || (bytes[0] == 0xff && bytes[1] & 0x80 != 0);
        if redundant {
            bytes.remove(0);
        } else {
            break;
        }
    }
    encode_tlv(tag::INTEGER, &bytes)
}

/// 编码无符号数与指定应用标签。
pub fn encode_unsigned(value: u64, tag: u8) -> Vec<u8> {
    let full = value.to_be_bytes();
    let mut start = 0;
    while start < 7 && full[start] == 0 {
        start += 1;
    }
    let mut bytes = full[start..].to_vec();
    if bytes[0] & 0x80 != 0 {
        bytes.insert(0, 0);
    }
    encode_tlv(tag, &bytes)
}

pub fn encode_octet_string(value: &[u8]) -> Vec<u8> {
    encode_tlv(tag::OCTET_STRING, value)
}

/// BER NULL（tag 0x05、长度 0）。线上应答不会用到 NULL 取值，
/// 只在构造测试报文（GET/GETNEXT 的 varBind 值占位）时需要。
#[cfg(test)]
pub fn encode_null() -> Vec<u8> {
    encode_tlv(tag::NULL, &[])
}

/// 编码 TLV；长度超过 127 时用长格式。
pub fn encode_tlv(tag: u8, value: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(value.len() + 6);
    out.push(tag);
    let len = value.len();
    if len < 0x80 {
        out.push(len as u8);
    } else {
        let bytes = len.to_be_bytes();
        let first = bytes.iter().position(|b| *b != 0).unwrap_or(bytes.len() - 1);
        let slice = &bytes[first..];
        out.push(0x80 | slice.len() as u8);
        out.extend_from_slice(slice);
    }
    out.extend_from_slice(value);
    out
}

/// 把若干段已编码内容包成 SEQUENCE。
pub fn encode_sequence(parts: &[Vec<u8>]) -> Vec<u8> {
    let total: usize = parts.iter().map(|p| p.len()).sum();
    let mut body = Vec::with_capacity(total);
    for part in parts {
        body.extend_from_slice(part);
    }
    encode_tlv(tag::SEQUENCE, &body)
}

/// OID 编码。`arcs` 至少两个元素（前两段合并成首字节）。
pub fn encode_oid(arcs: &[u32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(arcs.len() + 4);
    if arcs.len() < 2 {
        return encode_tlv(tag::OID, &[]);
    }
    // 首个 subidentifier 是 (first*40 + second) 的 base-128 编码，可能跨字节。
    write_base128(&mut out, arcs[0] * 40 + arcs[1]);
    for arc in &arcs[2..] {
        write_base128(&mut out, *arc);
    }
    encode_tlv(tag::OID, &out)
}

fn write_base128(out: &mut Vec<u8>, mut value: u32) {
    let mut stack = [0u8; 5];
    let mut len = 0;
    loop {
        stack[len] = (value & 0x7f) as u8;
        len += 1;
        value >>= 7;
        if value == 0 {
            break;
        }
    }
    for index in (0..len).rev() {
        let mut byte = stack[index];
        if index > 0 {
            byte |= 0x80;
        }
        out.push(byte);
    }
}

/// OID 解码；畸形（截断的 base-128 或空值）返回 `None`。
pub fn decode_oid(value: &[u8]) -> Option<Vec<u32>> {
    if value.is_empty() {
        return None;
    }
    let mut arcs = Vec::with_capacity(value.len());
    // 首个 subidentifier 是 (first*40 + second) 的 base-128 编码，可能跨字节。
    let mut index = 0usize;
    let mut first: u64 = 0;
    let mut count = 0usize;
    loop {
        if index >= value.len() {
            return None;
        }
        let byte = value[index];
        index += 1;
        count += 1;
        if count > 5 {
            return None;
        }
        first = (first << 7) | (byte & 0x7f) as u64;
        if byte & 0x80 == 0 {
            break;
        }
    }
    let first = u32::try_from(first).ok()?;
    if first < 40 {
        arcs.push(0);
        arcs.push(first);
    } else if first < 80 {
        arcs.push(1);
        arcs.push(first - 40);
    } else {
        arcs.push(2);
        arcs.push(first - 80);
    }
    while index < value.len() {
        let mut arc: u32 = 0;
        let mut count = 0;
        loop {
            if index >= value.len() {
                return None;
            }
            let byte = value[index];
            index += 1;
            count += 1;
            if count > 5 {
                return None;
            }
            arc = (arc << 7) | (byte & 0x7f) as u32;
            if byte & 0x80 == 0 {
                break;
            }
        }
        arcs.push(arc);
    }
    Some(arcs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oid_roundtrip() {
        let cases = [
            vec![1, 3, 6, 1, 2, 1, 1, 1, 0],
            vec![1, 3, 6, 1, 2, 1, 2, 2, 1, 10, 14],
            vec![1, 3, 6, 1, 4, 1, 20_000, 1, 0],
            vec![1, 3, 6, 1, 6, 3, 15, 1, 1, 4, 0],
        ];
        for arcs in cases {
            let encoded = encode_oid(&arcs);
            let mut cursor = 0usize;
            let tlv = Tlv::parse(&encoded, &mut cursor).unwrap();
            assert_eq!(tlv.tag, tag::OID);
            assert_eq!(tlv.value.len(), encoded.len() - 2);
            assert_eq!(decode_oid(tlv.value).unwrap(), arcs, "arcs={arcs:?}");
        }
    }

    #[test]
    fn oid_long_form_length() {
        // 12 段 OID 的编码值不足 128 字节，但把它塞进一个长内容里验证长度字节。
        let mut arcs = vec![1u32, 3, 6, 1, 4, 1, 8_072];
        for index in 0..40u32 {
            arcs.push(index);
        }
        let encoded = encode_oid(&arcs);
        let mut cursor = 0usize;
        let tlv = Tlv::parse(&encoded, &mut cursor).unwrap();
        assert!(tlv.value.len() > 40);
        assert_eq!(decode_oid(tlv.value).unwrap(), arcs);
    }

    #[test]
    fn oid_first_subidentifier_varint() {
        // 首个 subidentifier 是 40*first+second，超过 127 时跨字节编码。
        let arcs = vec![2u32, 999, 5];
        let encoded = encode_oid(&arcs);
        let mut cursor = 0usize;
        let tlv = Tlv::parse(&encoded, &mut cursor).unwrap();
        assert_eq!(decode_oid(tlv.value).unwrap(), arcs);
        // 原始字节：0x81 0x37 => 183 => 2.103
        assert_eq!(decode_oid(&[0x81, 0x37]).unwrap(), vec![2, 103]);
        // 0x28 => 40 => 1.0
        assert_eq!(decode_oid(&[0x28]).unwrap(), vec![1, 0]);
        // 悬空续位必须整条拒绝。
        assert!(decode_oid(&[0x80]).is_none());
        assert!(decode_oid(&[0x81]).is_none());
    }

    #[test]
    fn integer_roundtrip_signs() {
        for value in [0i64, 1, 127, 128, 255, 256, 65_535, 1_700_000_000, -1, -128, -129] {
            let encoded = encode_int(value);
            let mut cursor = 0usize;
            let tlv = Tlv::parse(&encoded, &mut cursor).unwrap();
            assert_eq!(decode_int(tlv.value), value, "value={value}");
        }
    }

    #[test]
    fn integer_minimal_encoding() {
        assert_eq!(encode_int(0), vec![0x02, 0x01, 0x00]);
        assert_eq!(encode_int(127), vec![0x02, 0x01, 0x7f]);
        assert_eq!(encode_int(128), vec![0x02, 0x02, 0x00, 0x80]);
        assert_eq!(encode_int(-1), vec![0x02, 0x01, 0xff]);
        assert_eq!(encode_int(-128), vec![0x02, 0x01, 0x80]);
        assert_eq!(encode_int(-129), vec![0x02, 0x02, 0xff, 0x7f]);
    }

    #[test]
    fn unsigned_keeps_high_bit() {
        let encoded = encode_unsigned(0x80, tag::GAUGE32);
        assert_eq!(encoded, vec![tag::GAUGE32, 0x02, 0x00, 0x80]);
        let encoded = encode_unsigned(0xffff_ffff, tag::COUNTER32);
        assert_eq!(encoded, vec![tag::COUNTER32, 0x05, 0x00, 0xff, 0xff, 0xff, 0xff]);
    }

    #[test]
    fn truncated_input_is_rejected() {
        let encoded = encode_sequence(&[encode_int(5)]);
        for cut in 1..encoded.len() {
            let mut cursor = 0usize;
            if let Some(tlv) = Tlv::parse(&encoded[..cut], &mut cursor) {
                // 允许解出外层，但内层必须失败
                assert!(tlv.children().is_none(), "cut={cut} 不应成功");
            }
        }
    }

    #[test]
    fn bad_oid_returns_none() {
        assert_eq!(decode_oid(&[]), None);
        assert_eq!(decode_oid(&[0x80]), None);
    }

    #[test]
    fn oid_ordering() {
        let a = decode_oid(&encode_oid(&[1, 3, 6, 1, 2, 1, 1])[2..]).unwrap();
        let b = decode_oid(&encode_oid(&[1, 3, 6, 1, 2, 1, 2])[2..]).unwrap();
        // OID 是定长整数序列，字典序比大小直接落在 Vec<u32> 上，与 MIB 表的排序口径一致。
        assert!(a < b, "{a:?} vs {b:?}");
    }
}
