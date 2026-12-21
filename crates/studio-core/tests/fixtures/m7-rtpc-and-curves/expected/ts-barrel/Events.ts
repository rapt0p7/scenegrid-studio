export default {
  "engage_combat": {
    "actions": [
      {
        "type": "set_rtpc",
        "param": "intensity",
        "value": 0.85
      },
      {
        "type": "set_mixer_state",
        "snapshotName": "combat",
        "condition": {
          "param": "intensity",
          "operator": ">=",
          "value": 0.5,
          "hysteresis": 0.05
        }
      },
      {
        "type": "play",
        "target": "engine_loop",
        "condition": {
          "param": "rpm",
          "operator": ">",
          "value": 0.1,
          "hysteresis": 0.02
        }
      }
    ]
  },
  "play_surface_step": {
    "actions": [
      {
        "type": "play",
        "target": "surface_step"
      }
    ]
  }
} as const;
