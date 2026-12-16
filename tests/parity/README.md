# Comparing two builds of the webhook

```bash
tests/parity/run.sh <base commit> [--all-types]
```

builds the webhook of `<base commit>` (in a worktree under `tests/parity/.work`) and of this tree, starts both with
the same schema and policies, sends both the same SubjectAccessReviews and prints every answer that differs. It needs
`cvc5` like the tests do (`CVC5` names the binary; `BASE_CVC5` names another one for the base build, when the two
need different versions), and no cluster. The exit code is 0 if no answer differs.

Use it for a change that should not change any answer, or to see exactly which answers a change changes. The cases
in `tests/testfiles` check the answers someone wrote down; this checks that nothing else moved.

What is sent, for every policy set of `tests/testfiles` and for both response types:

- the SubjectAccessReview of every case of the set;
- variants of those: the verb, the group, the resource and the version as `*`, and without a name, a namespace and
  selectors;
- a sweep of resource types of the schema with every verb, as the users of the set's cases and as a user no policy
  names: the subresources and their parents, or every type with `--all-types` (slower);
- a resource the schema does not know, and non-resource requests.

Two answers are the same if the HTTP status is the same and the `status` of the review is the same JSON, after
generated entity ids are replaced and conditions and the policy ids in a reason are sorted (the server fixes no
order for either).

`cargo test` in `tests/parity/` runs the unit tests of the comparison.
