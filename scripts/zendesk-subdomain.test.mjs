import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import test from 'node:test';
import vm from 'node:vm';
import { build } from 'esbuild';

const bundle = await build({
    entryPoints: [new URL('../webview/shared/zendesk.ts', import.meta.url).pathname],
    bundle: true,
    write: false,
    format: 'iife',
    globalName: 'zendesk',
    platform: 'browser',
});
const context = {};
vm.runInNewContext(`${bundle.outputFiles[0].text}; this.zendesk = zendesk;`, context);
const { zendeskSubdomain } = context.zendesk;

test('Settings saves only subdomains the desktop vouches for', async () => {
    const cases = JSON.parse(
        await readFile(
            new URL('../src-tauri/src/tools/connectors/mcp/zendesk_subdomains.json', import.meta.url),
            'utf8',
        ),
    );
    for (const [typed, saved] of cases) {
        assert.equal(zendeskSubdomain(typed), saved, JSON.stringify(typed));
    }
});
