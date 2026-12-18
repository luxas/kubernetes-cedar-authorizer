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

What is sent, for every policy set of `tests/testfiles`, to both builds started with `AUTHORIZATION_RESPONSE_TYPE=cedar`
(a build without CEL conditions refuses any other value at start; a base with them answers `cedar` conditions):

- the SubjectAccessReview of every case of the set;
- variants of those: the verb, the group, the resource and the version as `*`, and without a name, a namespace and
  selectors;
- a sweep of resource types of the schema with every verb, as the users of the set's cases and as a user no policy
  names: the subresources and their parents, or every type with `--all-types` (slower);
- a resource the schema does not know, and non-resource requests.

Two answers are the same if the HTTP status is the same and the `status` of the review is the same JSON, after
generated entity ids are replaced and conditions and the policy ids in a reason are sorted (the server fixes no
order for either). Each condition is compared by id, effect, type and text. A base that answers with the
`conditionsChain` of `conditional_authz_4` is read as v1.38.0-rc.0 writes it (the id with the domain
`kubernetes.cedarpolicy.com/`, the CEL type `authorizer.kubernetes.io/cel`), so a head that lacks the domain or keeps
the old type differs. One error text varies from run to run of the same build: an entity with an attribute its type
does not declare names one of those attributes, not always the same one; that name is replaced by `<attribute>`.

Each run makes its own worktree of the base under the work directory, so two runs on one repository (with two
`PARITY_WORKDIR`s) do not remove each other's worktree.

`cargo test` in `tests/parity/` runs the unit tests of the comparison.
