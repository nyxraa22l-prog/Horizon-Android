// Litematica's file side: a reader for NBT (big endian, already decompressed), the `.litematic`
// decoder, how a schematic sits in the world, and its material list. Only `std`, so its tests
// run with `rustc --test`. The bundle adds it to the game as crate::game::litematica_schem.
use std::collections::HashMap;

/// The most blocks (not air) one schematic may hold; a bigger one is refused, not half drawn.
pub const MAX_BLOCKS: usize = 2_000_000;

#[derive(Debug, Clone, PartialEq)]
pub enum Nbt {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    ByteArray(Vec<i8>),
    String(String),
    List(Vec<Nbt>),
    Compound(Vec<(String, Nbt)>),
    IntArray(Vec<i32>),
    LongArray(Vec<i64>),
}

impl Nbt {
    pub fn get(&self, key: &str) -> Option<&Nbt> {
        match self {
            Nbt::Compound(entries) => entries.iter().find(|(name, _)| name == key).map(|(_, tag)| tag),
            _ => None,
        }
    }
    pub fn int(&self) -> Option<i32> {
        match self {
            Nbt::Byte(v) => Some(i32::from(*v)),
            Nbt::Short(v) => Some(i32::from(*v)),
            Nbt::Int(v) => Some(*v),
            Nbt::Long(v) => i32::try_from(*v).ok(),
            _ => None,
        }
    }
    pub fn str(&self) -> Option<&str> {
        match self {
            Nbt::String(v) => Some(v),
            _ => None,
        }
    }
    pub fn list(&self) -> Option<&[Nbt]> {
        match self {
            Nbt::List(v) => Some(v),
            _ => None,
        }
    }
    pub fn entries(&self) -> Option<&[(String, Nbt)]> {
        match self {
            Nbt::Compound(v) => Some(v),
            _ => None,
        }
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.at.checked_add(n).filter(|end| *end <= self.bytes.len()).ok_or("The file ends too early")?;
        let out = &self.bytes[self.at..end];
        self.at = end;
        Ok(out)
    }
    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn i16(&mut self) -> Result<i16, String> {
        Ok(i16::from_be_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn i32(&mut self) -> Result<i32, String> {
        Ok(i32::from_be_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn i64(&mut self) -> Result<i64, String> {
        Ok(i64::from_be_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn length(&mut self) -> Result<usize, String> {
        let n = self.i32()?;
        usize::try_from(n).map_err(|_| "A negative length".to_owned())
    }
    fn string(&mut self) -> Result<String, String> {
        let n = usize::from(self.i16()? as u16);
        Ok(String::from_utf8_lossy(self.take(n)?).into_owned())
    }
    fn payload(&mut self, kind: u8, depth: u32) -> Result<Nbt, String> {
        if depth > 48 {
            return Err("Too deeply nested".into());
        }
        Ok(match kind {
            1 => Nbt::Byte(self.u8()? as i8),
            2 => Nbt::Short(self.i16()?),
            3 => Nbt::Int(self.i32()?),
            4 => Nbt::Long(self.i64()?),
            5 => Nbt::Float(f32::from_bits(self.i32()? as u32)),
            6 => Nbt::Double(f64::from_bits(self.i64()? as u64)),
            7 => {
                let n = self.length()?;
                Nbt::ByteArray(self.take(n)?.iter().map(|b| *b as i8).collect())
            }
            8 => Nbt::String(self.string()?),
            9 => {
                let item = self.u8()?;
                let n = self.length()?;
                if item == 0 && n > 0 {
                    return Err("A list of nothing".into());
                }
                // Each item takes at least a byte, so a length past what is left is a lie.
                if n > self.bytes.len() - self.at {
                    return Err("A list longer than the file".into());
                }
                let mut items = Vec::with_capacity(n);
                for _ in 0..n {
                    items.push(self.payload(item, depth + 1)?);
                }
                Nbt::List(items)
            }
            10 => {
                let mut entries = Vec::new();
                loop {
                    let kind = self.u8()?;
                    if kind == 0 {
                        break;
                    }
                    let name = self.string()?;
                    entries.push((name, self.payload(kind, depth + 1)?));
                }
                Nbt::Compound(entries)
            }
            11 => {
                let n = self.length()?;
                if n > (self.bytes.len() - self.at) / 4 {
                    return Err("An array longer than the file".into());
                }
                let mut items = Vec::with_capacity(n);
                for _ in 0..n {
                    items.push(self.i32()?);
                }
                Nbt::IntArray(items)
            }
            12 => {
                let n = self.length()?;
                if n > (self.bytes.len() - self.at) / 8 {
                    return Err("An array longer than the file".into());
                }
                let mut items = Vec::with_capacity(n);
                for _ in 0..n {
                    items.push(self.i64()?);
                }
                Nbt::LongArray(items)
            }
            other => return Err(format!("An unknown tag type {other}")),
        })
    }
}

/// The root compound of an uncompressed NBT file.
pub fn parse(bytes: &[u8]) -> Result<Nbt, String> {
    let mut reader = Reader { bytes, at: 0 };
    let kind = reader.u8()?;
    if kind != 10 {
        return Err("Not an NBT file".into());
    }
    reader.string()?;
    reader.payload(10, 0)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    /// From the schematic's lowest corner.
    pub pos: [i32; 3],
    /// Into `Schematic::palette`.
    pub id: u16,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Schematic {
    pub name: String,
    /// The box all regions fit in.
    pub size: [i32; 3],
    /// `minecraft:stone` or `minecraft:oak_stairs[facing=north,half=bottom]`.
    pub palette: Vec<String>,
    pub blocks: Vec<Block>,
}

fn is_air(name: &str) -> bool {
    matches!(name, "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air")
}

fn state_name(entry: &Nbt) -> Option<String> {
    let name = entry.get("Name")?.str()?;
    let mut text = name.to_owned();
    if let Some(properties) = entry.get("Properties").and_then(Nbt::entries) {
        let mut pairs: Vec<String> = properties.iter().filter_map(|(key, value)| Some(format!("{key}={}", value.str()?))).collect();
        pairs.sort();
        if !pairs.is_empty() {
            text.push('[');
            text.push_str(&pairs.join(","));
            text.push(']');
        }
    }
    Some(text)
}

/// The value at `index` of a litematic's block array: `bits` wide each, one after the other across
/// the longs with no padding.
pub fn unpack(longs: &[i64], bits: u32, index: usize) -> u64 {
    let bit = index as u64 * u64::from(bits);
    let (word, offset) = ((bit >> 6) as usize, (bit & 63) as u32);
    let mask = (1u64 << bits) - 1;
    let mut value = longs.get(word).map_or(0, |w| *w as u64) >> offset;
    if offset + bits > 64 {
        value |= longs.get(word + 1).map_or(0, |w| *w as u64) << (64 - offset);
    }
    value & mask
}

struct Region {
    min: [i32; 3],
    size: [i32; 3],
    palette: Vec<String>,
    longs: Vec<i64>,
}

fn triple(tag: &Nbt) -> Option<[i32; 3]> {
    Some([tag.get("x")?.int()?, tag.get("y")?.int()?, tag.get("z")?.int()?])
}

fn regions(root: &Nbt) -> Result<Vec<Region>, String> {
    let entries = root.get("Regions").and_then(Nbt::entries).ok_or("This is not a .litematic file (no Regions)")?;
    let mut out = Vec::new();
    for (name, region) in entries {
        let pos = region.get("Position").and_then(triple).ok_or_else(|| format!("Region {name} has no Position"))?;
        let size = region.get("Size").and_then(triple).ok_or_else(|| format!("Region {name} has no Size"))?;
        let palette = region
            .get("BlockStatePalette")
            .and_then(Nbt::list)
            .ok_or_else(|| format!("Region {name} has no palette"))?
            .iter()
            .map(|entry| state_name(entry).ok_or_else(|| format!("Region {name} has a bad palette entry")))
            .collect::<Result<Vec<_>, _>>()?;
        let longs = match region.get("BlockStates") {
            Some(Nbt::LongArray(longs)) => longs.clone(),
            _ => return Err(format!("Region {name} has no blocks")),
        };
        // A negative size grows the region backwards from its position.
        let min = [0, 1, 2].map(|i| pos[i] + size[i].min(0).saturating_add(if size[i] < 0 { 1 } else { 0 }));
        out.push(Region { min, size: size.map(i32::abs), palette, longs });
    }
    if out.is_empty() {
        return Err("The schematic has no regions".into());
    }
    Ok(out)
}

/// A `.litematic` (decompressed NBT) read into blocks that are not air.
pub fn decode(bytes: &[u8], name: &str) -> Result<Schematic, String> {
    let root = parse(bytes)?;
    if root.get("Regions").is_none() {
        return decode_sponge(&root, name);
    }
    let regions = regions(&root)?;
    let low = [0, 1, 2].map(|i| regions.iter().map(|r| r.min[i]).min().unwrap_or(0));
    let high = [0, 1, 2].map(|i| regions.iter().map(|r| r.min[i] + r.size[i]).max().unwrap_or(0));
    let mut schematic = Schematic { name: name.to_owned(), size: [0, 1, 2].map(|i| high[i] - low[i]), ..Default::default() };
    let mut ids: HashMap<String, u16> = HashMap::new();
    for region in &regions {
        let [ax, ay, az] = region.size;
        let count = (ax as usize).saturating_mul(ay as usize).saturating_mul(az as usize);
        if count == 0 {
            continue;
        }
        let bits = (usize::BITS - region.palette.len().saturating_sub(1).leading_zeros()).max(2);
        if (region.longs.len() as u64) * 64 < count as u64 * u64::from(bits) {
            return Err("A region has fewer block values than its size".into());
        }
        // Where each palette entry goes in the schematic's own palette (air has none).
        let mut map: Vec<Option<u16>> = Vec::with_capacity(region.palette.len());
        for entry in &region.palette {
            if is_air(entry.split('[').next().unwrap_or("")) {
                map.push(None);
                continue;
            }
            let next = ids.len();
            let id = *ids.entry(entry.clone()).or_insert_with(|| {
                schematic.palette.push(entry.clone());
                next as u16
            });
            map.push(Some(id));
        }
        for index in 0..count {
            let value = unpack(&region.longs, bits, index) as usize;
            let Some(Some(id)) = map.get(value).copied() else { continue };
            let (x, z, y) = (index % ax as usize, (index / ax as usize) % az as usize, index / (ax as usize * az as usize));
            if schematic.blocks.len() >= MAX_BLOCKS {
                return Err(format!("More than {MAX_BLOCKS} blocks: too big for this phone"));
            }
            schematic.blocks.push(Block {
                pos: [region.min[0] + x as i32 - low[0], region.min[1] + y as i32 - low[1], region.min[2] + z as i32 - low[2]],
                id,
            });
        }
    }
    if schematic.palette.len() > usize::from(u16::MAX) {
        return Err("Too many kinds of blocks".into());
    }
    Ok(schematic)
}

/// One varint of a Sponge `.schem` block array.
fn varint(data: &[i8], at: &mut usize) -> Option<u32> {
    let (mut value, mut shift) = (0u32, 0u32);
    loop {
        let byte = *data.get(*at)? as u8;
        *at += 1;
        value |= u32::from(byte & 0x7f).checked_shl(shift)?;
        if byte & 0x80 == 0 {
            return Some(value);
        }
        shift += 7;
        if shift > 28 {
            return None;
        }
    }
}

/// A Sponge `.schem` (version 2 or 3) read into blocks that are not air.
pub fn decode_sponge(root: &Nbt, name: &str) -> Result<Schematic, String> {
    let root = root.get("Schematic").unwrap_or(root);
    let dim = |key: &str| root.get(key).and_then(Nbt::int).filter(|v| *v > 0).ok_or_else(|| format!("This is not a .litematic or .schem file (no {key})"));
    let (width, height, length) = (dim("Width")?, dim("Height")?, dim("Length")?);
    let holder = root.get("Blocks").unwrap_or(root);
    let palette_tag = holder.get("Palette").and_then(Nbt::entries).ok_or("The .schem has no palette")?;
    let data = match holder.get("Data").or_else(|| holder.get("BlockData")) {
        Some(Nbt::ByteArray(data)) => data,
        _ => return Err("The .schem has no block data".into()),
    };
    let mut names: Vec<String> = vec![String::new(); palette_tag.len()];
    for (state, index) in palette_tag {
        let index = index.int().ok_or("A .schem palette entry has no number")? as usize;
        if index >= names.len() {
            return Err("A .schem palette number is out of range".into());
        }
        names[index] = state.clone();
    }
    let mut schematic = Schematic { name: name.to_owned(), size: [width, height, length], ..Default::default() };
    let mut ids: Vec<Option<u16>> = Vec::with_capacity(names.len());
    for state in &names {
        if state.is_empty() || is_air(state.split('[').next().unwrap_or("")) {
            ids.push(None);
        } else {
            ids.push(Some(schematic.palette.len() as u16));
            schematic.palette.push(state.clone());
        }
    }
    if schematic.palette.len() > usize::from(u16::MAX) {
        return Err("Too many kinds of blocks".into());
    }
    let count = (width as usize).saturating_mul(height as usize).saturating_mul(length as usize);
    let mut at = 0usize;
    for index in 0..count {
        let Some(value) = varint(data, &mut at) else { return Err("The .schem has fewer block values than its size".into()) };
        let Some(Some(id)) = ids.get(value as usize).copied() else { continue };
        if schematic.blocks.len() >= MAX_BLOCKS {
            return Err(format!("More than {MAX_BLOCKS} blocks: too big for this phone"));
        }
        let (x, z, y) = (index % width as usize, (index / width as usize) % length as usize, index / (width as usize * length as usize));
        schematic.blocks.push(Block { pos: [x as i32, y as i32, z as i32], id });
    }
    Ok(schematic)
}

/// Where a block of the schematic (`local`, from its lowest corner) sits after `turns` quarter turns
/// about the vertical axis, still counted from the lowest corner of the turned box.
pub fn turn(local: [i32; 3], size: [i32; 3], turns: u8) -> [i32; 3] {
    let [x, y, z] = local;
    let [sx, _, sz] = size;
    match turns % 4 {
        0 => [x, y, z],
        1 => [sz - 1 - z, y, x],
        2 => [sx - 1 - x, y, sz - 1 - z],
        _ => [z, y, sx - 1 - x],
    }
}

/// The size of the box after `turns` quarter turns.
pub fn turned_size(size: [i32; 3], turns: u8) -> [i32; 3] {
    if turns % 2 == 1 {
        [size[2], size[1], size[0]]
    } else {
        size
    }
}

/// The block's name without `minecraft:` and its properties.
pub fn short_name(state: &str) -> &str {
    let base = state.split('[').next().unwrap_or(state);
    base.strip_prefix("minecraft:").unwrap_or(base)
}

/// How many of each block the schematic needs, the most first.
pub fn materials(schematic: &Schematic) -> Vec<(String, u32)> {
    let mut per_state = vec![0u32; schematic.palette.len()];
    for block in &schematic.blocks {
        if let Some(count) = per_state.get_mut(usize::from(block.id)) {
            *count += 1;
        }
    }
    let mut totals: HashMap<&str, u32> = HashMap::new();
    for (state, count) in schematic.palette.iter().zip(per_state) {
        *totals.entry(short_name(state)).or_insert(0) += count;
    }
    let mut list: Vec<(String, u32)> = totals.into_iter().map(|(name, count)| (name.to_owned(), count)).collect();
    list.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    list
}

/// A translucent colour for the block's ghost, always the same for the same block.
pub fn ghost_color(state: &str, alpha: u32) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in short_name(state).bytes() {
        hash = (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193);
    }
    let hue = (hash % 360) as f32;
    let saturation = 0.45 + (hash >> 9 & 0xff) as f32 / 255.0 * 0.4;
    let value = 0.75 + (hash >> 17 & 0x7f) as f32 / 127.0 * 0.25;
    let (r, g, b) = hsv(hue, saturation, value);
    alpha.min(255) << 24 | u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)
}

fn hsv(hue: f32, saturation: f32, value: f32) -> (u8, u8, u8) {
    let c = value * saturation;
    let x = c * (1.0 - ((hue / 60.0) % 2.0 - 1.0).abs());
    let m = value - c;
    let (r, g, b) = match (hue / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let byte = |v: f32| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    (byte(r), byte(g), byte(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(out: &mut Vec<u8>, text: &str) {
        out.extend((text.len() as u16).to_be_bytes());
        out.extend(text.as_bytes());
    }
    fn tag(out: &mut Vec<u8>, kind: u8, key: &str) {
        out.push(kind);
        name(out, key);
    }
    fn int_triple(out: &mut Vec<u8>, key: &str, v: [i32; 3]) {
        tag(out, 10, key);
        for (axis, value) in ["x", "y", "z"].iter().zip(v) {
            tag(out, 3, axis);
            out.extend(value.to_be_bytes());
        }
        out.push(0);
    }
    fn pack(values: &[u64], bits: u32) -> Vec<i64> {
        let mut longs = vec![0u64; (values.len() * bits as usize).div_ceil(64).max(1)];
        for (i, v) in values.iter().enumerate() {
            let bit = i * bits as usize;
            longs[bit >> 6] |= v << (bit & 63);
            if (bit & 63) + bits as usize > 64 {
                longs[(bit >> 6) + 1] |= v >> (64 - (bit & 63));
            }
        }
        longs.into_iter().map(|l| l as i64).collect()
    }
    /// A one-region litematic.
    fn litematic(pos: [i32; 3], size: [i32; 3], palette: &[&str], values: &[u64]) -> Vec<u8> {
        let bits = (usize::BITS - palette.len().saturating_sub(1).leading_zeros()).max(2);
        let mut out = Vec::new();
        tag(&mut out, 10, "");
        tag(&mut out, 3, "Version");
        out.extend(6i32.to_be_bytes());
        tag(&mut out, 10, "Regions");
        tag(&mut out, 10, "Main");
        int_triple(&mut out, "Position", pos);
        int_triple(&mut out, "Size", size);
        tag(&mut out, 9, "BlockStatePalette");
        out.push(10);
        out.extend((palette.len() as i32).to_be_bytes());
        for entry in palette {
            let (base, props) = entry.split_once('[').map_or((*entry, ""), |(a, b)| (a, b.trim_end_matches(']')));
            tag(&mut out, 8, "Name");
            name(&mut out, base);
            if !props.is_empty() {
                tag(&mut out, 10, "Properties");
                for pair in props.split(',') {
                    let (k, v) = pair.split_once('=').unwrap();
                    tag(&mut out, 8, k);
                    name(&mut out, v);
                }
                out.push(0);
            }
            out.push(0);
        }
        let longs = pack(values, bits);
        tag(&mut out, 12, "BlockStates");
        out.extend((longs.len() as i32).to_be_bytes());
        for l in longs {
            out.extend(l.to_be_bytes());
        }
        out.push(0); // Main
        out.push(0); // Regions
        out.push(0); // root
        out
    }

    #[test]
    fn reads_a_small_schematic() {
        // 2 x 1 x 2, x first then z: stone, air, stone, stone.
        let bytes = litematic([0, 0, 0], [2, 1, 2], &["minecraft:air", "minecraft:stone"], &[1, 0, 1, 1]);
        let s = decode(&bytes, "t").unwrap();
        assert_eq!(s.size, [2, 1, 2]);
        assert_eq!(s.palette, vec!["minecraft:stone"]);
        let at: Vec<[i32; 3]> = s.blocks.iter().map(|b| b.pos).collect();
        assert_eq!(at, vec![[0, 0, 0], [0, 0, 1], [1, 0, 1]]);
    }

    #[test]
    fn reads_a_sponge_schem() {
        let mut out = Vec::new();
        tag(&mut out, 10, "Schematic");
        for (key, v) in [("Width", 2i16), ("Height", 1), ("Length", 2)] {
            tag(&mut out, 2, key);
            out.extend(v.to_be_bytes());
        }
        tag(&mut out, 10, "Palette");
        for (key, v) in [("minecraft:air", 0i32), ("minecraft:stone", 1)] {
            tag(&mut out, 3, key);
            out.extend(v.to_be_bytes());
        }
        out.push(0);
        tag(&mut out, 7, "BlockData");
        out.extend(4i32.to_be_bytes());
        out.extend([1u8, 0, 0, 1]);
        out.push(0);
        let mut file = Vec::new();
        tag(&mut file, 10, "");
        file.extend(out);
        file.push(0);
        let got = decode(&file, "t.schem").unwrap();
        assert_eq!(got.size, [2, 1, 2]);
        assert_eq!(got.blocks.len(), 2);
        assert_eq!(got.blocks[0].pos, [0, 0, 0]);
        assert_eq!(got.blocks[1].pos, [1, 0, 1]);
    }

    #[test]
    fn values_that_cross_a_long() {
        // Five kinds -> 3 bits; 30 values cross the 64-bit edges.
        let palette = ["minecraft:air", "a:one", "a:two", "a:three", "a:four"];
        let values: Vec<u64> = (0..30u64).map(|i| i % 5).collect();
        let longs = pack(&values, 3);
        for (i, v) in values.iter().enumerate() {
            assert_eq!(unpack(&longs, 3, i), *v, "value {i}");
        }
        let bytes = litematic([0, 0, 0], [30, 1, 1], &palette, &values);
        let s = decode(&bytes, "t").unwrap();
        assert_eq!(s.blocks.len(), 24);
        assert_eq!(s.blocks[0].pos, [1, 0, 0]);
    }

    #[test]
    fn negative_size_grows_backwards() {
        let bytes = litematic([10, 5, 10], [-2, 1, 1], &["minecraft:air", "minecraft:dirt"], &[1, 1]);
        let s = decode(&bytes, "t").unwrap();
        assert_eq!(s.size, [2, 1, 1]);
        assert_eq!(s.blocks.len(), 2);
    }

    #[test]
    fn properties_are_part_of_the_name() {
        let bytes = litematic([0, 0, 0], [1, 1, 1], &["minecraft:air", "minecraft:oak_stairs[half=bottom,facing=north]"], &[1]);
        let s = decode(&bytes, "t").unwrap();
        assert_eq!(s.palette, vec!["minecraft:oak_stairs[facing=north,half=bottom]"]);
        assert_eq!(materials(&s), vec![("oak_stairs".to_owned(), 1)]);
    }

    #[test]
    fn bad_files_are_refused_not_panicked() {
        assert!(decode(&[], "t").is_err());
        assert!(decode(&[1, 2, 3], "t").is_err());
        let bytes = litematic([0, 0, 0], [2, 2, 2], &["minecraft:air", "minecraft:stone"], &[1; 8]);
        for cut in 0..bytes.len() {
            let _ = decode(&bytes[..cut], "t");
        }
        // A list that says it is a billion items long.
        let mut lie = vec![10, 0, 0, 9, 0, 1, b'a', 10];
        lie.extend(1_000_000_000i32.to_be_bytes());
        assert!(parse(&lie).is_err());
    }

    #[test]
    fn four_turns_come_back_and_stay_inside() {
        let size = [3, 2, 5];
        for turns in 0..4u8 {
            let box_size = turned_size(size, turns);
            for x in 0..3 {
                for y in 0..2 {
                    for z in 0..5 {
                        let p = turn([x, y, z], size, turns);
                        assert!(p[0] >= 0 && p[0] < box_size[0], "{turns} {p:?}");
                        assert!(p[1] == y && p[2] >= 0 && p[2] < box_size[2], "{turns} {p:?}");
                    }
                }
            }
        }
        // Distinct blocks stay distinct.
        let mut seen = std::collections::HashSet::new();
        for x in 0..3 {
            for z in 0..5 {
                assert!(seen.insert(turn([x, 0, z], size, 1)));
            }
        }
        // Three turns undo one.
        assert_eq!(turn(turn([2, 1, 4], size, 1), [5, 2, 3], 3), [2, 1, 4]);
    }

    #[test]
    fn materials_are_counted_and_ordered() {
        let bytes = litematic([0, 0, 0], [4, 1, 1], &["minecraft:air", "minecraft:stone", "minecraft:dirt"], &[2, 1, 1, 1]);
        let s = decode(&bytes, "t").unwrap();
        assert_eq!(materials(&s), vec![("stone".to_owned(), 3), ("dirt".to_owned(), 1)]);
    }

    #[test]
    fn ghost_colors_are_stable_and_translucent() {
        let a = ghost_color("minecraft:stone", 0x66);
        assert_eq!(a, ghost_color("minecraft:stone[x=y]", 0x66));
        assert_eq!(a >> 24, 0x66);
        assert_ne!(a, ghost_color("minecraft:dirt", 0x66));
    }
}
