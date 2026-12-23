import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import process from 'node:process';
import { fileURLToPath, pathToFileURL } from 'node:url';

export const PINNED_SCENEGRID_COMMIT = '7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5';
const POSITIVE_FIXTURES = [
    'minimal-valid',
    'multi-bus-basic',
    'm3-mixing-and-events',
    'm6-composite-sounds',
    'm7-rtpc-and-curves',
    'm8-music-and-smartloop'
];

function parseArgs(argv) {
    const args = {
        consoleDir: process.env.SCENEGRID_CONSOLE_DIR ?? '',
        packageDir: '',
        failOnWarnings: false,
        allowUnpinned: false
    };

    for (let i = 0; i < argv.length; i++) {
        const token = argv[i];
        if (token === '--console-dir') {
            args.consoleDir = argv[i + 1] ?? '';
            i++;
        } else if (token.startsWith('--console-dir=')) {
            args.consoleDir = token.slice('--console-dir='.length);
        } else if (token === '--package-dir') {
            args.packageDir = argv[i + 1] ?? '';
            i++;
        } else if (token.startsWith('--package-dir=')) {
            args.packageDir = token.slice('--package-dir='.length);
        } else if (token === '--fail-on-warnings') {
            args.failOnWarnings = true;
        } else if (token === '--allow-unpinned') {
            args.allowUnpinned = true;
        } else {
            throw new Error(`Unknown argument: ${token}`);
        }
    }

    return args;
}

function readJson(filePath) {
    return JSON.parse(fs.readFileSync(filePath, 'utf8'));
}

function assembleSplitPayload(splitDir, combinedRef) {
    const payload = {
        manifest: readJson(path.join(splitDir, 'sound-manifest.json')),
        buses: readJson(path.join(splitDir, 'buses.json')),
        snapshots: readJson(path.join(splitDir, 'snapshots.json')),
        soundMap: readJson(path.join(splitDir, 'sound-map.json')),
        events: readJson(path.join(splitDir, 'events.json')),
        banks: readJson(path.join(splitDir, 'banks.json')),
        precalculatedSizes: readJson(path.join(splitDir, 'audio-sizes.json'))
    };

    const rtpcManifestPath = path.join(splitDir, 'rtpc-manifest.json');
    if (fs.existsSync(rtpcManifestPath)) {
        payload.rtpcManifest = readJson(rtpcManifestPath);
    }

    const musicFsmPath = path.join(splitDir, 'music-fsm.json');
    if (fs.existsSync(musicFsmPath)) {
        payload.musicFSM = readJson(musicFsmPath);
    }

    if (combinedRef.sequencer && typeof combinedRef.sequencer === 'object') {
        payload.sequencer = combinedRef.sequencer;
    }
    if (typeof combinedRef.ramQuotaMb === 'number') {
        payload.ramQuotaMb = combinedRef.ramQuotaMb;
    }
    if (typeof combinedRef.globalVoiceLimit === 'number') {
        payload.globalVoiceLimit = combinedRef.globalVoiceLimit;
    }
    if (typeof combinedRef.seed === 'number') {
        payload.seed = combinedRef.seed;
    }

    return payload;
}

function verifyPinnedCommit(consoleDir, allowUnpinned) {
    let headSha = '';
    try {
        headSha = execFileSync('git', ['-C', consoleDir, 'rev-parse', 'HEAD'], {
            encoding: 'utf8'
        }).trim();
    } catch (error) {
        if (!allowUnpinned) {
            throw new Error(
                `Unable to read git HEAD commit in --console-dir (${consoleDir}): ${error.message}`,
                { cause: error }
            );
        }
        return 'unknown (unpinned override)';
    }

    if (headSha !== PINNED_SCENEGRID_COMMIT && !allowUnpinned) {
        throw new Error(
            `Pinned commit mismatch in ${consoleDir}: expected ${PINNED_SCENEGRID_COMMIT}, found ${headSha}. Pass --allow-unpinned to override.`
        );
    }

    return headSha;
}

async function loadConsistencyChecker(consoleDir) {
    const builtEntry = path.join(consoleDir, 'packages', 'engine', 'dist', 'engine.es.js');
    if (!fs.existsSync(builtEntry)) {
        throw new Error(
            `Built @scene-grid/engine bundle not found at ${builtEntry}. Build SceneGrid Console first (e.g. npm ci && npm run build in packages/engine).`
        );
    }

    const mod = await import(pathToFileURL(builtEntry).href);
    const ConsistencyChecker = mod.ConsistencyChecker ?? mod.default?.ConsistencyChecker;
    if (typeof ConsistencyChecker?.validate !== 'function') {
        throw new Error(`ConsistencyChecker.validate export was not found in ${builtEntry}.`);
    }
    return ConsistencyChecker;
}

async function main() {
    const args = parseArgs(process.argv.slice(2));
    if (!args.consoleDir) {
        throw new Error(
            'Missing SceneGrid Console checkout path. Pass --console-dir <path-to-rapt0p7-scenegrid-console> or set SCENEGRID_CONSOLE_DIR.'
        );
    }

    const consoleDir = path.resolve(args.consoleDir);
    const actualSha = verifyPinnedCommit(consoleDir, args.allowUnpinned);

    const schemaPath = path.join(consoleDir, 'packages', 'mcp-server', 'generated', 'schema.json');
    if (!fs.existsSync(schemaPath)) {
        throw new Error(`Pinned Draft-07 schema not found at ${schemaPath}.`);
    }

    let Ajv;
    try {
        ({ default: Ajv } = await import('ajv'));
    } catch {
        try {
            const consoleRequire = createRequire(path.join(consoleDir, 'package.json'));
            const ajvEntry = consoleRequire.resolve('ajv');
            const mod = await import(pathToFileURL(ajvEntry).href);
            Ajv = mod.default?.default ?? mod.default;
        } catch (error) {
            throw new Error(
                `Missing npm dependency 'ajv'. Run 'npm ci' in --console-dir (${consoleDir}) or 'npm install --no-package-lock' in tools/compat-verify first: ${error.message}`,
                { cause: error }
            );
        }
    }

    const ajv = new Ajv({ allErrors: true, strict: false });
    const schema = readJson(schemaPath);
    const validateSchema = ajv.compile(schema);
    const ConsistencyChecker = await loadConsistencyChecker(consoleDir);

    const scriptDir = path.dirname(fileURLToPath(import.meta.url));
    const fixturesRoot = path.resolve(
        scriptDir,
        '..',
        '..',
        'crates',
        'studio-core',
        'tests',
        'fixtures'
    );

    let failed = false;
    console.log(`SceneGrid Console path: ${consoleDir}`);
    console.log(`Verified commit SHA:    ${actualSha} (pinned: ${PINNED_SCENEGRID_COMMIT})`);

    for (const fixtureName of POSITIVE_FIXTURES) {
        const expectedDir = path.join(fixturesRoot, fixtureName, 'expected');
        const combinedPayload = readJson(path.join(expectedDir, 'combined', 'scenegrid.config.json'));
        const splitPayload = assembleSplitPayload(path.join(expectedDir, 'split'), combinedPayload);

        for (const [variant, payload] of [
            ['combined', combinedPayload],
            ['split-reassembled', splitPayload]
        ]) {
            const schemaValid = validateSchema(payload);
            const [isConsistent, report] = ConsistencyChecker.validate(payload, {
                isReturnWithReport: true
            });
            const errorCount = report.errors.length;
            const warningCount = report.warnings.length;

            console.log(
                `[${fixtureName}:${variant}] schema=${schemaValid ? 'PASS' : 'FAIL'} ` +
                    `consistent=${isConsistent} errors=${errorCount} warnings=${warningCount}`
            );

            if (!schemaValid) {
                failed = true;
                console.error('  Schema errors:', JSON.stringify(validateSchema.errors, null, 2));
            }
            if (!isConsistent || errorCount > 0) {
                failed = true;
                for (const err of report.errors) {
                    console.error(`  Engine error: ${err}`);
                }
            }
            if (args.failOnWarnings && warningCount > 0) {
                failed = true;
                for (const warn of report.warnings) {
                    console.error(`  Engine warning (--fail-on-warnings): ${warn}`);
                }
            }
        }
    }

    if (args.packageDir) {
        const pkgDir = path.resolve(args.packageDir);
        const configPath = path.join(pkgDir, 'scenegrid.config.json');
        const payload = fs.existsSync(configPath)
            ? readJson(configPath)
            : assembleSplitPayload(pkgDir, {});

        const schemaValid = validateSchema(payload);
        const [isConsistent, report] = ConsistencyChecker.validate(payload, {
            isReturnWithReport: true
        });
        const errorCount = report.errors.length;
        const warningCount = report.warnings.length;

        console.log(
            `[package:${pkgDir}] schema=${schemaValid ? 'PASS' : 'FAIL'} ` +
                `consistent=${isConsistent} errors=${errorCount} warnings=${warningCount}`
        );

        for (const entry of Object.values(payload.manifest ?? {})) {
            const relUrl = String(entry.url).replace(/^\//, '');
            const assetFile = path.join(pkgDir, relUrl);
            if (!fs.existsSync(assetFile)) {
                failed = true;
                console.error(`  Missing exported WAV asset: ${assetFile}`);
            }
        }

        if (!schemaValid) {
            failed = true;
            console.error('  Schema errors:', JSON.stringify(validateSchema.errors, null, 2));
        }
        if (!isConsistent || errorCount > 0) {
            failed = true;
            for (const err of report.errors) {
                console.error(`  Engine error: ${err}`);
            }
        }
        if (args.failOnWarnings && warningCount > 0) {
            failed = true;
            for (const warn of report.warnings) {
                console.error(`  Engine warning (--fail-on-warnings): ${warn}`);
            }
        }
    }

    if (failed) {
        process.exitCode = 1;
        return;
    }

    console.log('All exported fixtures passed upstream schema and ConsistencyChecker verification.');
}

main().catch(error => {
    console.error(`[compat-verify] ERROR: ${error.message}`);
    process.exitCode = 1;
});
