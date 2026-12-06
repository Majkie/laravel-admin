import { spawn } from 'node:child_process';
import { binary, port, prepare, runDir } from './prepare.mjs';

prepare();
const options = { cwd: runDir, stdio: 'inherit' };
const server = spawn(binary, ['serve', '--host', '127.0.0.1', '--port', port], options);
const worker = spawn(binary, ['queue:work', '--quiet'], options);
const stop = (signal) => {
    server.kill(signal);
    worker.kill(signal);
};
for (const signal of ['SIGINT', 'SIGTERM']) process.on(signal, () => stop(signal));
server.on('exit', (code) => {
    worker.kill('SIGTERM');
    process.exit(code ?? 0);
});
