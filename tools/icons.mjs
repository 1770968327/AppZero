import { Resvg } from '@resvg/resvg-js'
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs'
const svg = readFileSync('src/assets/appzero.svg')
const out = 'src-tauri/icons'
mkdirSync(out, { recursive: true })
const sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
const header = Buffer.alloc(6 + 16 * sizes.length)
header.writeUInt16LE(1, 2)
header.writeUInt16LE(sizes.length, 4)
let offset = header.length
const blobs = sizes.map((size, i) => {
  const png = new Resvg(svg, { fitTo: { mode: 'width', value: size } }).render().asPng()
  if ([32, 128, 256].includes(size)) writeFileSync(`${out}/${size}x${size}.png`, png)
  const row = 6 + i * 16
  header.writeUInt8(size % 256, row)
  header.writeUInt8(size % 256, row + 1)
  header.writeUInt16LE(1, row + 4)
  header.writeUInt16LE(32, row + 6)
  header.writeUInt32LE(png.length, row + 8)
  header.writeUInt32LE(offset, row + 12)
  offset += png.length
  return png
})
writeFileSync(out + '/icon.ico', Buffer.concat([header, ...blobs]))
