#!/usr/bin/env node
import { runCli, type CliIO } from './cli.js';

const color =
  process.stderr.isTTY === true &&
  process.env['NO_COLOR'] === undefined &&
  process.env['TERM'] !== 'dumb';

const io: CliIO = {
  stdout: (text) => {
    process.stdout.write(text);
  },
  stderr: (text) => {
    process.stderr.write(text);
  },
  color,
  cwd: process.cwd(),
  env: process.env,
};

process.exitCode = runCli(process.argv.slice(2), io);
