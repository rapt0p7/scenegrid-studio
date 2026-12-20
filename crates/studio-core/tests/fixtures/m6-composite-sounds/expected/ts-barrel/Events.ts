export default {
  "play_composites": {
    "actions": [
      {
        "type": "play",
        "target": "footstep_container"
      },
      {
        "type": "play",
        "target": "heavy_impact_layered",
        "delay": 50.0
      },
      {
        "type": "play",
        "target": "surface_switch",
        "delay": 100.0
      },
      {
        "type": "play",
        "target": "forest_scatterer",
        "delay": 150.0
      }
    ]
  },
  "stop_scatterer": {
    "actions": [
      {
        "type": "stop",
        "target": "forest_scatterer",
        "options": {
          "allowTail": true
        }
      }
    ]
  }
} as const;
