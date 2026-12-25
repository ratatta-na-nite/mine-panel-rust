import json
import unittest
from unittest.mock import patch

import agent


class AgentTests(unittest.TestCase):
    def setUp(self):
        self.config = dict(running=True, memory=2048, version="1.21.1", players=5)

    def test_limits_before_docker(self):
        for name, value in (("version", "${HOME}"), ("memory", 9999),
                            ("players", True), ("running", "true")):
            with self.assertRaises(ValueError):
                agent.compose_spec({**self.config, name: value})

    @patch("agent.subprocess.run")
    def test_start_and_stop(self, run):
        run.return_value.stdout = "container"
        self.assertEqual(agent.reconcile("mp123", self.config, None), "running")
        first = run.call_args_list[0]
        self.assertEqual(first.args[0][-3:], ["up", "-d", "game"])
        game = json.loads(first.kwargs["input"])["services"]["game"]
        self.assertEqual(game["environment"]["VERSION"], "1.21.1")
        self.assertEqual(game["volumes"], ["world:/data"])
        run.reset_mock()
        run.return_value.stdout = ""
        stopped = {**self.config, "running": False}
        self.assertEqual(agent.reconcile("mp123", stopped, self.config), "stopped")
        self.assertEqual(run.call_args_list[0].args[0][-2:], ["stop", "game"])

    def test_local_limits(self):
        limits = dict(memory=2048, cpus=1, players=5)
        for key, value in limits.items():
            with self.assertRaises(ValueError):
                agent.compose_spec({**self.config, "cpus": 1, key: value + 1}, limits)
        spec = agent.compose_spec({**self.config, "cpus": 1}, limits)
        self.assertEqual(json.loads(spec)["services"]["game"]["cpus"], 1)

    @patch("agent.BLOCKED")
    @patch("agent.subprocess.run")
    def test_disk_stop(self, run, blocked):
        blocked.exists.return_value = False
        run.return_value.stdout = "1048576 /data"
        self.assertEqual(agent.reconcile("mp123", self.config, None, disk=1), "error")
        blocked.touch.assert_called_once()
        self.assertEqual(run.call_args.args[0][-2:], ["stop", "game"])

    def test_requires_https(self):
        with self.assertRaises(ValueError):
            agent.post("http://example.org", "claim", {})


if __name__ == "__main__":
    unittest.main()
