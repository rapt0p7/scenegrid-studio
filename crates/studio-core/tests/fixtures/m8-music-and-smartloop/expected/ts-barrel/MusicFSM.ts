export default {
  "initialState": "explore",
  "globalEdges": [
    {
      "targetState": "combat",
      "conditions": [
        {
          "param": "combat_intensity",
          "operator": ">=",
          "value": 0.9
        }
      ],
      "syncRule": {
        "type": "ExactPulse",
        "pulseOffset": 240
      },
      "interruptable": true,
      "crossfadeDuration": 200.0,
      "transitionRegionName": "bridge",
      "stingerId": "stinger_hit"
    }
  ],
  "states": {
    "combat": {
      "id": "combat",
      "soundId": "music_theme",
      "sequencerRegion": "combat",
      "activeSnapshot": "battle_mix",
      "edges": []
    },
    "explore": {
      "id": "explore",
      "soundId": "music_theme",
      "sequencerRegion": "explore",
      "edges": [
        {
          "targetState": "combat",
          "conditions": [
            {
              "param": "tension",
              "operator": ">=",
              "value": 0.6
            }
          ],
          "syncRule": "NextBar",
          "interruptable": true,
          "crossfadeDuration": 250.0,
          "transitionRegionName": "bridge",
          "stingerId": "stinger_hit"
        }
      ]
    }
  }
} as const;
