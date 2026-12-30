// The job verifies GitHub provenance first. Reconstruct each feed from the
// attested index and the downloaded bytes, never sign arbitrary input strings.
import { createHash } from 'node:crypto'
import { createReadStream } from 'node:fs'
import { mkdir, readFile, stat, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { publicKey, signedFeed } from './release-key.mjs'

const dir = 'target/core'
const out = 'target/core-feeds'
const { version, protocol, publicKey: embedded, assets } =
  JSON.parse(await readFile(join(dir, 'core-release.json'), 'utf8'))
if (typeof version !== 'string' || !/^\d+\.\d+\.\d+$/.test(version) ||
    'v' + version !== process.env.CORE_TAG || embedded !== publicKey ||
    !Number.isSafeInteger(protocol) || protocol < 1 || protocol > 0xffffffff) {
  throw new Error('Unexpected Core version, public key or protocol')
}
const platforms = ['macos-aarch64', 'macos-x86_64', 'linux-x86_64', 'windows-x86_64']
if (Object.keys(assets).length !== platforms.length) throw new Error('Invalid Core platform list')
const feeds = new Map()
async function verifyAsset(file, expected) {
  const { size } = await stat(file)
  if (!size || size > 128 * 1024 * 1024 || size !== expected?.size) {
    throw new Error('Invalid Core size for ' + file)
  }
  const hash = createHash('sha256')
  for await (const chunk of createReadStream(file)) hash.update(chunk)
  const sha256 = hash.digest('hex')
  if (sha256 !== expected.sha256) throw new Error('Core digest mismatch for ' + file)
  return { size, sha256 }
}

for (const target of platforms) {
  const file = join(dir, 'helmr-core-' + target + (target.startsWith('windows') ? '.exe' : ''))
  const asset = await verifyAsset(file, assets[target])
  if (assets[target].xz) {
    const xz = await verifyAsset(file + '.xz', assets[target].xz)
    if (xz.size < asset.size) asset.xz = xz
  }
  feeds.set(target, JSON.stringify({ version, protocol, ...asset }))
}
await mkdir(out)
for (const [platform, feed] of feeds) {
  await writeFile(join(out, 'core-' + platform + '.json'), signedFeed('helmr-core-v1', platform, feed))
}
