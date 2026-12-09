"""Unit tests of the harness that need no cluster: python3 e2e/harness/test_run.py

The update step reads the object, then writes it with the resourceVersion read. A controller can
write in between, and the write gets 409 Conflict; the step then reads and writes once more
(blind review 1, m-1; review 2, NIT-4). Only a 409 is retried, and only once.
"""

import os
import sys
import unittest

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import run  # noqa: E402


class Reply:
    def __init__(self, status, body=None):
        self.status, self.body, self.message = status, body or {}, f"status {status}"


class FakeApi:
    """Answers GET with the object and PUT with the statuses given, in order."""

    def __init__(self, put_statuses):
        self.put_statuses = list(put_statuses)
        self.calls = []

    def request(self, method, path, body=None, user=None, groups=(), content_type="application/json", timeout=60, extra=None):
        self.calls.append(method)
        if method == "GET":
            return Reply(200, {"metadata": {"name": "x", "resourceVersion": str(len(self.calls))}, "spec": {"replicas": 0}})
        return Reply(self.put_statuses.pop(0))


def update(put_statuses):
    runner = run.Runner.__new__(run.Runner)
    runner.api = FakeApi(put_statuses)
    runner.extra = None
    step = {"verb": "update", "group": "apps", "resource": "deployments", "subresource": "scale", "name": "x",
            "merge": {"spec": {"replicas": 10}}}
    reply = runner.do(step, "ns", "e2e-user", [])
    return reply.status, runner.api.calls


class UpdateRetry(unittest.TestCase):
    def test_a_409_is_read_and_written_once_more(self):
        self.assertEqual(update([409, 200]), (200, ["GET", "PUT", "GET", "PUT"]))

    def test_a_second_409_is_the_answer(self):
        self.assertEqual(update([409, 409]), (409, ["GET", "PUT", "GET", "PUT"]))

    def test_other_statuses_are_not_retried(self):
        for status in (200, 403, 422, 500):
            self.assertEqual(update([status]), (status, ["GET", "PUT"]), status)


if __name__ == "__main__":
    unittest.main()
