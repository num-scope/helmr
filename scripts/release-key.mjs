import { createPrivateKey, createPublicKey, sign, verify } from 'node:crypto'

const key = createPrivateKey(process.env.HELMR_UPDATE_SIGNING_KEY)
const pub = createPublicKey(key)
export const publicKey = pub.export({ type: 'spki', format: 'der' }).subarray(-32).toString('base64')
if (key.asymmetricKeyType !== 'ed25519' || publicKey !== process.env.HELMR_UPDATE_PUBLIC_KEY) {
  throw new Error('Signing key does not match the embedded update public key')
}

export function signedFeed(domain, channel, feed) {
  const payload = Buffer.from(domain + '\n' + channel + '\n' + feed)
  const signature = sign(null, payload, key)
  if (!verify(null, payload, pub, signature)) throw new Error('Invalid release signature')
  return JSON.stringify({ feed, signature: signature.toString('base64') })
}
