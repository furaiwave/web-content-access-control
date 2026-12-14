import { createApi } from './api.ts'
import { createAuth } from './auth.ts'
import { createBackend } from './backend.ts'
import { loadConfig } from './config.ts'
import { createProxy } from './proxy.ts'

const config = loadConfig()
const backend = createBackend(config.backendUrl, config.internalToken)
const auth = createAuth(config.adminPassword, config.sessionSecret)

createApi(auth, backend).listen(config.apiPort, config.host, () => {
  console.log(`admin API on http://${config.host}:${config.apiPort}`)
})

createProxy({
  check: backend.check,
  connectPorts: config.connectPorts,
  failOpen: config.failOpen,
}).listen(config.proxyPort, config.host, () => {
  console.log(`filtering proxy on ${config.host}:${config.proxyPort}`)
})
