"""Reproducible OFL derivative. Creates three standalone TrueType faces
and compact WOFF2 files for WebView2. No OS fonts are changed.
Run with Python 3.12, fonttools==4.69.1, brotli==1.2.1.
"""
import hashlib
import shutil
import sys
import urllib.request
from pathlib import Path

from fontTools import subset
from fontTools.otlLib.builder import buildLookup, buildSingleSubstSubtable
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib import TTFont
from fontTools.ttLib.tables import otTables as ot
from fontTools.ttLib.tables._c_m_a_p import CmapSubtable
from fontTools.varLib.instancer import instantiateVariableFont

ROOT = Path(__file__).resolve().parents[1]
WEB = ROOT / 'src' / 'fonts'
OUT = ROOT / 'out' / 'staging' / 'AppZero-Round'
SRC = ROOT / '.tools' / 'fonts'
FAMILY = 'AppZero Round'
ZH = '净空圆'
STAMP = 3859228800
WEIGHTS = {400: ('Regular', '常规', 485, 87), 500: ('Medium', '中等', 605, 110), 700: ('Bold', '粗体', 795, 143)}
SHAS = {
    'LXGW975YuanSC-400W.ttf': 'd14f5a453a221525f0db4887412712cbc03a84d0dc44ce2d22d51d1c136ed9a1',
    'LXGW975YuanSC-500W.ttf': 'f2ab724d799497b9eafed501528fbc15ba6987769b767ab450ee28f7b81bb4d8',
    'LXGW975YuanSC-700W.ttf': 'f392de4cba941f3c44c7770cfed7ac3c658b46b7e3a4b2546fe155010109d403',
    'Nunito.ttf': 'bb55a5ca5c2042335b3991af27c4d0705d0ef41cac6164ac737fd8f2a1e85207'
}


def source(file):
    path = SRC / file
    if not path.exists():
        SRC.mkdir(exist_ok=True, parents=True)
        url = ('https://raw.githubusercontent.com/google/fonts/main/ofl/nunito/Nunito%5Bwght%5D.ttf'
               if file == 'Nunito.ttf' else 'https://github.com/lxgw/975Yuan/releases/download/26.07.26/' + file)
        data = urllib.request.urlopen(url, timeout=90).read()
        assert hashlib.sha256(data).hexdigest() == SHAS[file]
        path.write_bytes(data)
    assert hashlib.sha256(path.read_bytes()).hexdigest() == SHAS[file]
    return TTFont(path, recalcTimestamp=False)


def oval(pen, center, mid, x, y, offset, reverse=False):
    # Rounded counters: leave a short vertical section for a less oval 0.
    x = round(x)
    y = round(y)
    def point(px, py):
        return (round(center + (-px if reverse else px)), round(mid + py))
    pen.moveTo(point(-x, offset))
    for k in (1, -1):
        pen.qCurveTo(point(-x*k, (offset + y * .63)*k),
                     point(-x*k * .58, (offset + y)*k), point(0, (offset+y)*k))
        pen.qCurveTo(point(x*k * .58, (offset+y)*k),
                     point(x*k, (offset + y*.63)*k), point(x*k, offset*k))
        if offset:
            pen.lineTo(point(x*k, -offset*k))
    pen.closePath()


def custom_zero(stroke, dotted):
    pen = TTGlyphPen(None)
    radius = 244 + round((stroke-87)*.15)
    oval(pen, 300, 353, radius, 274, 87)
    oval(pen, 300, 353, radius-stroke, 274-round(stroke*.88), 87, True)
    if dotted:
        oval(pen, 300, 353, 43, 50, 0)
    return pen.glyph(), (600, 300-radius)


def capital_i(stroke):
    # Distinct from Nunito's tailed lowercase l and the numeral 1.
    pen = TTGlyphPen(None)
    half = round(stroke/2)
    span = 158 + round(stroke*.2)
    r = round(stroke*.42)
    cx = span+47
    stem = half
    fillet = 15
    pen.moveTo((cx-stem, 2*r+fillet))
    for k in (1, -1):
        def pt(x, y):
            return (round(cx+x*k), y if k == 1 else 706-y)
        pen.lineTo(pt(-stem, 706-2*r-fillet))
        pen.qCurveTo(pt(-stem, 706-2*r), pt(-stem-fillet, 706-2*r))
        pen.lineTo(pt(-span+r, 706-2*r))
        pen.qCurveTo(pt(-span, 706-2*r), pt(-span,706-r), pt(-span,706),pt(-span+r,706))
        pen.lineTo(pt(span-r,706))
        pen.qCurveTo(pt(span,706),pt(span,706-r),pt(span,706-2*r),pt(span-r,706-2*r))
        pen.lineTo(pt(stem+fillet,706-2*r))
        pen.qCurveTo(pt(stem,706-2*r),pt(stem,706-2*r-fillet))
    pen.closePath()
    return pen.glyph(), (cx*2,47)


def data_variant(font):
    # Add a standard 'zero' feature without discarding the original GSUB layout.
    table = font['GSUB'].table
    lookup = buildLookup([buildSingleSubstSubtable({'zero': 'zero.AppZeroData'})])
    entry = ot.FeatureRecord()
    entry.FeatureTag = 'zero'
    entry.Feature = ot.Feature()
    entry.Feature.FeatureParams = None
    entry.Feature.LookupListIndex = [len(table.LookupList.Lookup)]
    entry.Feature.LookupCount = 1
    table.LookupList.Lookup.append(lookup)
    table.LookupList.LookupCount = len(table.LookupList.Lookup)
    index = len(table.FeatureList.FeatureRecord)
    assert not any(f.FeatureTag == 'zero' for f in table.FeatureList.FeatureRecord)
    table.FeatureList.FeatureRecord.append(entry)
    table.FeatureList.FeatureCount = index+1
    for rec in table.ScriptList.ScriptRecord:
        for lang in [rec.Script.DefaultLangSys] + [s.LangSys for s in rec.Script.LangSysRecord]:
            if lang is not None:
                lang.FeatureIndex.append(index)
                lang.FeatureCount = len(lang.FeatureIndex)


def naming(font, cn, weight, style, chinese_style):
    copyright = cn['name'].getDebugName(0) + '\n' + font['name'].getDebugName(0)
    copyright += '\nAppZero Round 1.000, adapted for AppZero, 2026.'
    names = font['name']
    for rec in list(names.names):
        if rec.nameID < 256:
            names.names.remove(rec)
    ps = 'AppZeroRound-' + style
    for lang, family, sty, regular in [(0x409, FAMILY, style, 'Regular'), (0x804, ZH, chinese_style, '常规')]:
        for num, content in {
            0: copyright,
            1: family if weight != 500 else family + ' ' + sty,
            2: sty if weight != 500 else regular,
            3: '1.000;APZ0;' + ps, 4: family + ' ' + sty,
            5: 'Version 1.000', 6: ps,
            9: 'AppZero Round, derived under SIL OFL 1.1. See included notices.',
            13: 'This Font Software is licensed under the SIL Open Font License, Version 1.1. See accompanying OFL-975Yuan.txt and OFL-Nunito.txt.',
            14: 'https://openfontlicense.org/open-font-license-official-text/',
            16: family, 17: sty
        }.items():
            names.setName(content, num, 3, 1, lang)


def web_characters():
    # GB 2312, common typography and all the application strings.
    chars = set()
    for i in range(161, 248):
        for j in range(161, 255):
            chars.update(bytes([i,j]).decode('gb2312','ignore'))
    for base in ('src', 'src-tauri/src'):
        for p in (ROOT / base).rglob('*'):
            if p.suffix in ('.rs','.ts','.tsx','.css','.html'):
                chars.update(p.read_text(encoding='utf-8'))
    return {ord(c) for c in chars} | set(range(0x3000, 0x3040)) | set(range(0xff01, 0xff60))


def face(weight):
    style, chinese, latin, stroke = WEIGHTS[weight]
    cn = source(f'LXGW975YuanSC-{weight}W.ttf')
    font = instantiateVariableFont(source('Nunito.ttf'), {'wght': latin}, inplace=True)
    font.recalcTimestamp = False
    assert font['head'].unitsPerEm == cn['head'].unitsPerEm == 1000
    cmap = dict(font.getBestCmap())
    latin_codes = set(cmap)
    for name,(glyph,metrics) in [('zero',custom_zero(stroke,False)), ('zero.AppZeroData',custom_zero(stroke,True)), ('I',capital_i(stroke))]:
        font['glyf'][name] = glyph
        font['hmtx'][name] = metrics
    data_variant(font)
    src_glyphs = cn['glyf']
    src_metrics = cn['hmtx']
    glyphs = font['glyf']
    metrics = font['hmtx']
    mapping = {}
    for cp, old_name in sorted(cn.getBestCmap().items()):
        if cp in cmap or 0xE000 <= cp <= 0xF8FF or cp < 256:
            continue
        if old_name not in mapping:
            name = 'uni%04X'%cp if cp < 0x10000 else 'u%05X'%cp
            if name in glyphs:
                name += '.az'
            g = src_glyphs[old_name]
            assert not g.isComposite()
            g.removeHinting()
            if g.numberOfContours > 0:
                # Align the optical centre of Han characters with Latin caps.
                g.coordinates.translate((0,-10))
            glyphs[name] = g
            metrics[name] = src_metrics[old_name]
            mapping[old_name] = name
        cmap[cp] = mapping[old_name]
    font.setGlyphOrder(glyphs.glyphOrder)
    font['cmap'].tables = []
    for fmt, platform, enc in [(4,0,3),(12,0,4),(4,3,1),(12,3,10)]:
        table = CmapSubtable.newSubtable(fmt)
        table.platformID,table.platEncID,table.language = platform,enc,0
        table.cmap = {cp:n for cp,n in cmap.items() if fmt==12 or cp<0xffff}
        font['cmap'].tables.append(table)
    for t in ['STAT','DSIG']:
        if t in font:
            del font[t]
    font['head'].fontRevision = 1.0
    font['head'].created = font['head'].modified = STAMP
    font['head'].macStyle = int(weight==700)
    font['hhea'].ascent, font['hhea'].descent, font['hhea'].lineGap = 951,-249,0
    os = font['OS/2']
    os.sTypoAscender,os.sTypoDescender,os.sTypoLineGap = 951,-249,0
    os.usWinAscent,os.usWinDescent = 1190,380
    os.usWeightClass = weight
    os.fsSelection = (1<<7) | (32 if weight==700 else 64 if weight==400 else 0)
    os.achVendID = 'APZ0'
    os.recalcUnicodeRanges(font)
    os.recalcCodePageRanges(font)
    naming(font,cn,weight,style,chinese)
    name = f'AppZeroRound-{style}'
    ttf = OUT/(name + '.ttf')
    font.save(ttf)
    print(name, len(cmap), 'Unicode code points', flush=True)
    web = TTFont(ttf,recalcTimestamp=False)
    opt = subset.Options()
    opt.name_IDs += [13,14,16,17]
    opt.name_languages = [0x409,0x804]
    opt.layout_features = ['kern','zero','locl','mark','mkmk','ccmp']
    opt.hinting = False
    sub = subset.Subsetter(options=opt)
    sub.populate(unicodes=latin_codes | web_characters())
    sub.subset(web)
    web.flavor='woff2'
    target = WEB/(name + '.woff2')
    web.save(target)
    check = TTFont(target)
    assert check['name'].getDebugName(1).startswith(FAMILY)
    assert len(set(check['hmtx'][check.getBestCmap()[c]][0] for c in range(48,58))) == 1
    assert any(rec.FeatureTag=='zero' for rec in check['GSUB'].table.FeatureList.FeatureRecord)
    assert all(ord(c) in check.getBestCmap() for c in 'AppZero净空安装程序预演卸载恢复中心')
    print(name, len(check.getBestCmap()), 'web characters', target.stat().st_size, flush=True)


if __name__ == '__main__':
    OUT.mkdir(parents=True,exist_ok=True)
    for license in ('OFL-975Yuan.txt','OFL-Nunito.txt'):
        shutil.copyfile(WEB/license, OUT/license)
    for weight in (map(int,sys.argv[1:]) if len(sys.argv)>1 else WEIGHTS):
        face(weight)
