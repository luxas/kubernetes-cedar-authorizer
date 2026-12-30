// The verb * where one action is conditional: star-writer may do anything on the configmaps of the
// namespace star, and update only the ones whose stored data has the key team.
// star-writer may do every action on the configmaps in the namespace star, and update only the configmaps whose
// stored data has the key team (case star-writer-any-verb-on-configmaps-with-one-conditional-action).
permit (
  principal is k8s::User,
  action,
  resource is core::configmaps
)
when { principal.username == "star-writer" && resource.namespace == "star" }
unless { action == k8s::Action::"update" };

permit (
  principal is k8s::User,
  action == k8s::Action::"update",
  resource is core::configmaps
)
when
{
  principal.username == "star-writer" &&
  resource.namespace == "star" &&
  resource has stored.v1.data &&
  resource.stored.v1.data.hasTag("team")
};

// star-updater may do every action on every resource, and update only the configmaps whose stored data has the key
// team (case star-updater-any-verb-on-configmaps-names-the-conditional-update). Unlike star-writer, the first policy
// applies to every resource, so every action before update in the schema is allowed.
permit (
  principal is k8s::User,
  action,
  resource
)
when { principal.username == "star-updater" }
unless { action == k8s::Action::"update" };

permit (
  principal is k8s::User,
  action == k8s::Action::"update",
  resource is core::configmaps
)
when
{
  principal.username == "star-updater" &&
  resource has stored.v1.data &&
  resource.stored.v1.data.hasTag("team")
};
