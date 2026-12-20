export default {
  "ambient_chirp_a": {
    "busId": "sfx"
  },
  "ambient_chirp_b": {
    "busId": "sfx"
  },
  "ambient_tail": {
    "busId": "sfx"
  },
  "footstep_container": {
    "isContainer": true,
    "busId": "sfx",
    "mode": "random_no_repeat",
    "sources": [
      "step_wood",
      {
        "id": "step_stone",
        "weight": 2.0
      },
      "step_gravel"
    ]
  },
  "forest_scatterer": {
    "isScatterer": true,
    "sources": [
      "ambient_chirp_a",
      {
        "id": "ambient_chirp_b",
        "weight": 1.5
      }
    ],
    "spawnRate": [
      400.0,
      1600.0
    ],
    "scatterDistance": [
      2.0,
      15.0
    ],
    "maxPolyphony": 4,
    "tail": "ambient_tail"
  },
  "heavy_impact_layered": {
    "isLayered": true,
    "busId": "sfx",
    "layers": [
      {
        "src": "impact_punch",
        "delay": 0.0,
        "volume": 1.0,
        "rate": 1.0
      },
      {
        "src": "impact_body",
        "delay": 25.0,
        "volume": 1.0,
        "rate": 0.95
      }
    ],
    "ducking": {
      "target": "music",
      "intensity": 0.6
    }
  },
  "impact_body": {
    "busId": "sfx"
  },
  "impact_punch": {
    "busId": "sfx"
  },
  "step_gravel": {
    "busId": "sfx"
  },
  "step_stone": {
    "busId": "sfx"
  },
  "step_wood": {
    "busId": "sfx"
  },
  "surface_switch": {
    "isSwitch": true,
    "busId": "sfx",
    "switchGroup": "surface",
    "switches": {
      "0": "step_wood",
      "1": "step_stone",
      "2": "footstep_container"
    },
    "defaultSwitch": "step_gravel",
    "hysteresis": 0.25
  }
} as const;
