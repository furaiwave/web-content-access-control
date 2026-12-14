// Starts the backend, the gateway and the admin panel together.
import { spawn, spawnSync } from 'node:child_process'
import { randomBytes } from 'node:crypto'
import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

const path = (relative) => fileURLToPath(new URL(`../${relative}`, import.meta.url))

if (!existsSync(path('.env'))) {
  const secret = () => randomBytes(24).toString('base64url')
  const env = readFileSync(path('.env.example'), 'utf8')
    .replace(/^ADMIN_PASSWORD=.*$/m, `ADMIN_PASSWORD=${secret().slice(0, 16)}`)
    .replace(/^SESSION_SECRET=.*$/m, `SESSION_SECRET=${secret()}`)
    .replace(/^INTERNAL_TOKEN=.*$/m, `INTERNAL_TOKEN=${secret()}`)
  writeFileSync(path('.env'), env, { mode: 0o600 })
  console.log('Створено .env з випадковими секретами. Пароль адміністратора — ADMIN_PASSWORD у цьому файлі.')
}
process.loadEnvFile(path('.env'))

const children = [
  ['cargo', ['run'], 'backend'],
  [process.execPath, ['--watch', 'src/main.ts'], 'gateway'],
  [process.execPath, ['node_modules/vite/bin/vite.js'], 'frontend'],
].map(([command, args, dir]) => spawn(command, args, { cwd: path(dir), stdio: 'inherit' }))

let stopping = false
function stop(code) {
  if (stopping) return
  stopping = true
  for (const { pid, exitCode } of children) {
    if (!pid || exitCode !== null) continue
    // On Windows the whole tree must go, or `cargo run` leaves the server behind.
    if (process.platform === 'win32') spawnSync('taskkill', ['/pid', String(pid), '/t', '/f'], { stdio: 'ignore' })
    else process.kill(pid, 'SIGTERM')
  }
  process.exitCode = code
}

for (const child of children) {
  child.on('error', (error) => {
    console.error(error.message)
    stop(1)
  })
  child.on('exit', (code) => stop(code ?? 1))
}
process.on('SIGINT', () => stop(0))
process.on('SIGTERM', () => stop(0))
