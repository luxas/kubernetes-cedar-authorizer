// STUB (poc/golean): replaces k8s.io/apimachinery/pkg/util/validation, whose real
// implementation is regexp-based (package-level regexp.MustCompile; golean does not
// model regexp and refuses the whole export).  The authorizer calls only these two
// functions.  SEMANTIC DEVIATION: both are replaced by a permissive version (the
// empty key is rejected as in the original's first branch; everything else, and any
// DNS-1123 subdomain, is accepted).  Differential runs compare the SAME staged source
// under go run and under golean, so this deviation is common to both sides.
package validation

import "k8s_io/apimachinery/pkg/util/validation/field"

func IsDomainPrefixedKey(fldPath *field.Path, key string) field.ErrorList {
	var allErrs field.ErrorList
	if len(key) == 0 {
		return append(allErrs, field.Required(fldPath, ""))
	}
	return allErrs
}

func IsDNS1123Subdomain(value string) []string { return nil }
