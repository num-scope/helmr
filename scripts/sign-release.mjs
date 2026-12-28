import { createHash, createPrivateKey, createPublicKey, sign, verify } from 'node:crypto'
import { createReadStream } from 'node:fs'
import { copyFile, mkdir, readFile, readdir, writeFile } from 'node:fs/promises'
import { join } from 'node:path'

const tag = process.env.GITHUB_REF_NAME
if (!/^v\d+\.\d+\.\d+$/.test(tag)) throw new Error('Expected vMAJOR.MINOR.PATCH')
const key = createPrivateKey(process.env.HELMR_UPDATE_SIGNING_KEY)
const pub = createPublicKey(key)
if (key.asymmetricKeyType !== 'ed25519' ||
    pub.export({ type: 'spki', format: 'der' }).subarray(-32).toString('base64') !== process.env.HELMR_UPDATE_PUBLIC_KEY) {
  throw new Error('Signing key does not match the public key embedded in the desktop')
}

const output = 'target/publish'
const checksums = []
await mkdir(output, { recursive: true })
if ((await readdir(output)).length) throw new Error('Expected a clean publication directory')

async function digest(path) {
  const hash = createHash('sha256')
  for await (const chunk of createReadStream(path)) hash.update(chunk)
  return hash.digest('hex')
}

for (const channel of ['win-x64', 'linux-x64', 'osx-arm64', 'osx-x64']) {
  const dir = join('target/artifacts', 'package-' + channel)
  const feed = await readFile(join(dir, 'releases.' + channel + '.json'), 'utf8')
  const { Assets } = JSON.parse(feed)
  const [asset] = Assets
  const name = 'Helmr-' + tag.slice(1) + '-' + channel + '-full.nupkg'
  if (Assets.length !== 1 || asset.PackageId !== 'Helmr' || asset.Type !== 'Full' ||
      'v' + asset.Version !== tag || asset.FileName !== name ||
      asset.SHA256.toLowerCase() !== await digest(join(dir, name))) {
    throw new Error('Invalid package for ' + channel)
  }
  const installers = (await readdir(dir)).filter(file =>
    file.includes(channel) && /^Helmr-[a-zA-Z0-9.-]+\.(exe|pkg|AppImage|zip)$/.test(file))
  if (!installers.some(file => file.endsWith(channel.startsWith('win') ? '.exe' :
      channel.startsWith('osx') ? '.pkg' : '.AppImage'))) {
    throw new Error('Installer missing for ' + channel)
  }
  for (const file of [name, ...installers]) {
    await copyFile(join(dir, file), join(output, file))
    checksums.push(await digest(join(output, file)) + '  ' + file)
  }
  const payload = Buffer.from('helmr-v1\n' + channel + '\n' + feed)
  const signature = sign(null, payload, key)
  if (!verify(null, payload, pub, signature)) throw new Error('Invalid release signature')
  await writeFile(join(output, channel + '.json'), JSON.stringify({ feed, signature: signature.toString('base64') }))
}
await writeFile(join(output, 'SHA256SUMS'), checksums.join('\n') + '\n')
