#!/usr/bin/env node
// Builds the wasm crate and generates both the browser and the Node bindings.
// The Node output exists only for Vitest, which loads the synthetic fixture.

import { spawnSync } from 'node:child_process'
import { existsSync, mkdirSync, writeFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const release = process.argv.includes('--release')
const profile = release ? 'release' : 'debug'
const wasmPath = join(root, 'target', 'wasm32-unknown-unknown', profile, 'cu_world_map_web.wasm')

const cargoArgs = [
  'build',
  '--locked',
  '-p',
  'cu-world-map-web',
  '--target',
  'wasm32-unknown-unknown',
]
if (release) cargoArgs.push('--release')
run('cargo', cargoArgs)

const bindgen = findBindgen()
mkdirSync(join(root, 'src', 'wasm'), { recursive: true })
mkdirSync(join(root, 'tests', 'wasm-node'), { recursive: true })
run(bindgen, [
  '--target',
  'web',
  '--out-dir',
  'src/wasm',
  '--out-name',
  'cu_world_map_web',
  wasmPath,
])
run(bindgen, [
  '--target',
  'nodejs',
  '--out-dir',
  'tests/wasm-node',
  '--out-name',
  'cu_world_map_web',
  wasmPath,
])
// The repository is an ES module package; the generated Node bindings use require/exports.
writeFileSync(join(root, 'tests', 'wasm-node', 'package.json'), '{"type":"commonjs"}\n')

function run(command, args) {
  const result = spawnSync(command, args, { cwd: root, stdio: 'inherit' })
  if (result.error) {
    console.error(`failed to run ${command}: ${result.error.message}`)
    process.exit(1)
  }
  if (result.status !== 0) {
    process.exit(result.status ?? 1)
  }
}

function findBindgen() {
  if (process.env.WASM_BINDGEN) return process.env.WASM_BINDGEN
  if (process.platform === 'win32') {
    const bundled = join(
      root,
      'tools',
      'wasm-bindgen-0.2.130-x86_64-pc-windows-msvc',
      'wasm-bindgen.exe',
    )
    if (existsSync(bundled)) return bundled
  }
  const candidate = 'wasm-bindgen'
  const probe = spawnSync(candidate, ['--version'], { stdio: 'ignore' })
  if (probe.error || probe.status !== 0) {
    console.error(
      'wasm-bindgen 0.2.130 is required. Download the release for your platform into tools/ ' +
        'or set WASM_BINDGEN to its path.',
    )
    process.exit(1)
  }
  return candidate
}
