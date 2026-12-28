// Keep the public update endpoint stable when changing release storage.
const upstream = 'https://github.com/num-scope/helmr/releases'
const feed = /^\/updates\/latest\/(win-x64|linux-x64|osx-arm64|osx-x64)\.json$/
const coreFeed = /^\/updates\/core\/(latest|v\d+\.\d+\.\d+)\/(core-(?:macos-aarch64|macos-x86_64|linux-x86_64|windows-x86_64)\.json)$/
const packagePath = /^\/updates\/v(\d+\.\d+\.\d+)\/(Helmr-\1-(?:win-x64|linux-x64|osx-arm64|osx-x64)-full\.nupkg)$/
const installer = /^\/updates\/(latest|v\d+\.\d+\.\d+)\/(Helmr-(?:win-x64-Setup\.exe|linux-x64\.AppImage|osx-(?:arm64|x64)-Setup\.pkg))$/

async function fromBucket(bucket, version, name, method, prefix) {
  if (!bucket) return null
  // One pointer promotes all platforms together after the release has been verified.
  if (version === 'latest') {
    const pointer = await bucket.get(prefix + 'latest/version')
    if (!pointer) return null
    version = (await pointer.text()).trim()
    if (!/^v\d+\.\d+\.\d+$/.test(version)) return null
  }
  const path = prefix + version + '/' + name
  return method === 'HEAD' ? bucket.head(path) : bucket.get(path)
}

export async function onRequest({ request, env, waitUntil }) {
  if (!['GET', 'HEAD'].includes(request.method)) return new Response(null, { status: 405 })
  const url = new URL(request.url)
  const manifest = feed.exec(url.pathname)
  const core = coreFeed.exec(url.pathname)
  const binary = packagePath.exec(url.pathname)
  const setup = installer.exec(url.pathname)
  if (!manifest && !core && !binary && !setup) return new Response(null, { status: 404 })

  url.search = ''
  const cache = caches.default
  const key = new Request(url)
  const cached = await cache.match(key)
  if (cached) return request.method === 'HEAD' ? new Response(null, cached) : cached

  const version = manifest ? 'latest' : core ? core[1] : setup ? setup[1] : 'v' + binary[1]
  const name = manifest ? manifest[1] + '.json' : (core || setup || binary)[2]
  const latest = version === 'latest'
  const headers = new Headers({
    'Content-Type': manifest || core ? 'application/json' : 'application/octet-stream',
    'X-Content-Type-Options': 'nosniff',
    'Cache-Control': latest ? 'public, max-age=60' : 'public, max-age=31536000, immutable',
  })
  if (setup) headers.set('Content-Disposition', 'attachment; filename="' + name + '"')
  const object = await fromBucket(env.HELMR_RELEASES, version, name, request.method, core ? 'core/' : '').catch(() => null)
  let body
  if (object) {
    headers.set('X-Helmr-Source', 'r2')
    headers.set('Content-Length', String(object.size))
    body = object.body ?? null
  } else if (core) {
    // Core binaries live on GitHub. Only the protected Helmr job publishes trusted feeds.
    return new Response(null, { status: 404 })
  } else {
    const path = latest ? 'latest/download/' + name : 'download/' + version + '/' + name
    const remote = await fetch(upstream + '/' + path, {
      method: request.method,
      headers: { 'User-Agent': 'Helmr-Updates' },
      redirect: 'follow',
    })
    if (remote.status !== 200) return new Response(null, { status: remote.status === 404 ? 404 : 502 })
    headers.set('X-Helmr-Source', 'github')
    const size = remote.headers.get('Content-Length')
    if (size && !remote.headers.has('Content-Encoding')) headers.set('Content-Length', size)
    body = remote.body
  }
  const response = new Response(body, { headers })
  if (request.method === 'GET') waitUntil(cache.put(key, response.clone()))
  return response
}
