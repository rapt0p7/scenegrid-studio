import type {} from '@scene-grid/engine';
import type BankManifest from './BankManifest.js';
import type Events from './Events.js';
import type RTPCManifest from './RTPCManifest.js';
import type Snapshots from './Snapshots.js';
import type SoundMap from './SoundMap.js';

export { default as Buses } from './Buses.js';
export { default as Snapshots } from './Snapshots.js';
export { default as SoundMap } from './SoundMap.js';
export { default as Events } from './Events.js';
export { default as BankManifest } from './BankManifest.js';
export { default as RTPCManifest } from './RTPCManifest.js';
export { default as MusicFSM } from './MusicFSM.js';
export { default as AudioSizes } from './audio-sizes.json' with { type: 'json' };
export { default as SoundManifest } from './sound-manifest.json' with { type: 'json' };

declare module '@scene-grid/engine' {
    export interface SceneGridRegistry {
        SoundIds: keyof typeof SoundMap;
        EventIds: keyof typeof Events;
        BankIds: keyof typeof BankManifest;
        SnapshotIds: keyof typeof Snapshots;
        GameParamIds: keyof typeof RTPCManifest;
    }
}
