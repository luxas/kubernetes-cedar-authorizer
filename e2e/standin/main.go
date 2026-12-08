// Command standin is a STAND-IN webhook used only to self-test the kind end-to-end harness.
// It is NOT a Cedar implementation: it answers SubjectAccessReview and
// AuthorizationConditionsReview from a static per-user rule table (the file named by
// STANDIN_RULES_FILE) and evaluates a tiny condition language, so that the harness can be shown to
// drive both phases of conditional authorization (authorization, then admission) end to end.
//
// Contract implemented (the same one the real webhook must provide):
//   - POST /authorize         SubjectAccessReview (authorization.k8s.io/v1), answered with status
//   - POST /conditionsreview  AuthorizationConditionsReview (authorization.k8s.io/v1alpha1), answered with response
//     (both paths accept either kind, discriminated by TypeMeta)
//   - GET /healthz, GET /readyz
//   - GET /debug/counters     optional, used by the harness for "acr_reviews" expectations
//
// Condition language (condition.type = "standin.example.com/v1"), evaluated on the admission request:
//
//	true | false | error
//	name-prefix:<p>   object.metadata.name (or the request name on DELETE) starts with p
//	label:<k>=<v>     object label equals v; old-label:<k>=<v> reads oldObject
//	data:<k>=<v>      object data[k] equals v; old-data:<k>=<v> reads oldObject
//	field:<a.b.0.c>=<v>, field:<path><=<n>   a field of the object (old-field: of oldObject)
//	operation:<OP>    the admission operation equals OP
//
// Conditions joined by " && " must all be true. Anything else (including "error") evaluates to an error.
package main

import (
	"crypto/tls"
	"encoding/json"
	"fmt"
	"log"
	"net/http"
	"os"
	"strconv"
	"strings"
	"sync"
)

type rule struct {
	User string `json:"user"`
	// Verbs the rule applies to at authorization time; empty means all verbs. A user without a
	// matching rule gets NoOpinion.
	Verbs []string `json:"verbs,omitempty"`
	// Versions restricts the rule to SubjectAccessReviews for these API versions (empty means all).
	Versions []string `json:"versions,omitempty"`
	// Decision is the authorization-time decision in the v1 wire format (type plus payload).
	Decision map[string]any `json:"decision"`
	// Behavior "http500" makes the SubjectAccessReview call fail. ACRBehavior "http500" makes the
	// AuthorizationConditionsReview call fail, and "malformed" answers it without a response.
	Behavior    string `json:"behavior,omitempty"`
	ACRBehavior string `json:"acrBehavior,omitempty"`
}

type server struct {
	rules []rule
	mu    sync.Mutex
	sars  int
	acrs  map[string]int
}

func main() {
	var cfg struct {
		Rules []rule `json:"rules"`
	}
	if f := os.Getenv("STANDIN_RULES_FILE"); f != "" {
		b, err := os.ReadFile(f)
		if err != nil {
			log.Fatal(err)
		}
		if err := json.Unmarshal(b, &cfg); err != nil {
			log.Fatal(err)
		}
	}
	s := &server{rules: cfg.Rules, acrs: map[string]int{}}
	mux := http.NewServeMux()
	if os.Getenv("STANDIN_MODE") == "convert" {
		mux.HandleFunc("/convert", convert)
		mux.HandleFunc("/readyz", func(w http.ResponseWriter, _ *http.Request) { fmt.Fprint(w, "ok") })
		log.Fatal((&http.Server{Addr: getenv("LISTEN_ADDR", "127.0.0.1:8444"), Handler: mux}).ListenAndServeTLS(
			getenv("TLS_CERT_PATH", "/kca/certs/server.crt"), getenv("TLS_KEY_PATH", "/kca/certs/server.key")))
	}
	mux.HandleFunc("/authorize", s.review)
	mux.HandleFunc("/conditionsreview", s.review)
	mux.HandleFunc("/healthz", func(w http.ResponseWriter, _ *http.Request) { fmt.Fprint(w, "ok") })
	mux.HandleFunc("/readyz", func(w http.ResponseWriter, _ *http.Request) { fmt.Fprint(w, "ok") })
	mux.HandleFunc("/debug/counters", s.counters)
	addr := getenv("LISTEN_ADDR", "127.0.0.1:8443")
	srv := &http.Server{Addr: addr, Handler: mux, TLSConfig: &tls.Config{MinVersion: tls.VersionTLS12}}
	log.Printf("standin (harness self-test only) listening on %s with %d rules", addr, len(s.rules))
	log.Fatal(srv.ListenAndServeTLS(getenv("TLS_CERT_PATH", "/kca/certs/server.crt"), getenv("TLS_KEY_PATH", "/kca/certs/server.key")))
}

func getenv(k, d string) string {
	if v := os.Getenv(k); v != "" {
		return v
	}
	return d
}

func (s *server) counters(w http.ResponseWriter, _ *http.Request) {
	s.mu.Lock()
	defer s.mu.Unlock()
	reply(w, map[string]any{"subjectAccessReviews": s.sars, "conditionsReviewsByUser": s.acrs})
}

func (s *server) review(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		http.Error(w, "POST only", http.StatusMethodNotAllowed)
		return
	}
	var in map[string]any
	if err := json.NewDecoder(r.Body).Decode(&in); err != nil {
		http.Error(w, err.Error(), http.StatusBadRequest)
		return
	}
	switch in["kind"] {
	case "SubjectAccessReview":
		s.sar(w, in)
	case "AuthorizationConditionsReview":
		s.acr(w, in)
	default:
		http.Error(w, fmt.Sprintf("unsupported kind %v", in["kind"]), http.StatusBadRequest)
	}
}

// path walks nested maps; a missing part yields nil.
func path(m any, keys ...string) any {
	for _, k := range keys {
		mm, ok := m.(map[string]any)
		if !ok {
			return nil
		}
		m = mm[k]
	}
	return m
}

func str(v any) string { s, _ := v.(string); return s }

func contains(l []string, v string) bool {
	for _, x := range l {
		if x == v {
			return true
		}
	}
	return false
}

// find returns the first rule of the user that matches; verb and version "" match every rule.
func (s *server) find(user, verb, version string) *rule {
	for i := range s.rules {
		r := &s.rules[i]
		if r.User == user && (verb == "" || len(r.Verbs) == 0 || contains(r.Verbs, verb)) &&
			(version == "" || len(r.Versions) == 0 || contains(r.Versions, version)) {
			return r
		}
	}
	return nil
}

func unconditional(typ, reason string) map[string]any {
	key := strings.ToLower(typ[:1]) + typ[1:]
	return map[string]any{"type": typ, key: map[string]any{"reason": reason}}
}

func (s *server) sar(w http.ResponseWriter, in map[string]any) {
	s.mu.Lock()
	s.sars++
	s.mu.Unlock()
	user := str(path(in, "spec", "user"))
	verb := str(path(in, "spec", "resourceAttributes", "verb"))
	version := str(path(in, "spec", "resourceAttributes", "version"))
	log.Printf("subject access review user=%q verb=%q version=%q resource=%q", user, verb, version, str(path(in, "spec", "resourceAttributes", "resource")))
	decision := unconditional("NoOpinion", "stand-in: no rule")
	// selfsubjectaccessreviews are left to RBAC (every authenticated user may create them), so that a
	// user can ask about its own permissions whatever its rules say.
	if r := s.find(user, verb, version); r != nil && str(path(in, "spec", "resourceAttributes", "resource")) != "selfsubjectaccessreviews" {
		if r.Behavior == "http500" {
			http.Error(w, "stand-in: injected failure", http.StatusInternalServerError)
			return
		}
		decision = r.Decision
	}
	// The attributes the apiserver sent are echoed in the reason, so the harness can pin that the
	// name of a create is unknown at authorization time.
	seen := fmt.Sprintf(" [seen verb=%q name=%q]", verb, str(path(in, "spec", "resourceAttributes", "name")))
	handled := map[string]bool{}
	if l, ok := path(in, "spec", "authorizationOptions", "handledDecisionTypes").([]any); ok {
		for _, t := range l {
			handled[str(t)] = true
		}
	}
	status := map[string]any{}
	switch typ := str(decision["type"]); {
	case typ == "Allow":
		status["allowed"], status["reason"] = true, str(path(decision, "allow", "reason"))+seen
	case typ == "Deny":
		status["denied"], status["reason"] = true, str(path(decision, "deny", "reason"))+seen
	case typ == "NoOpinion":
		status["reason"] = str(path(decision, "noOpinion", "reason")) + seen
	case typ == "ConditionsMap" && handled["ConditionsMap"]:
		status["conditionalDecision"] = decision
	case typ == "ConditionsMap":
		// The client cannot handle conditions: fail closed (Deny if there is a Deny condition, else NoOpinion).
		if l, _ := path(decision, "conditionsMap", "denyConditions").([]any); len(l) > 0 {
			status["denied"], status["reason"] = true, "stand-in: failed closed"
		} else {
			status["reason"] = "stand-in: failed closed"
		}
	default:
		status["denied"], status["reason"] = true, "stand-in: unsupported decision type "+typ
	}
	in["status"] = status
	reply(w, in)
}

func (s *server) acr(w http.ResponseWriter, in map[string]any) {
	adm, _ := path(in, "request", "admissionRequest").(map[string]any)
	user := str(path(adm, "userInfo", "username"))
	s.mu.Lock()
	s.acrs[user]++
	s.mu.Unlock()
	if r := s.find(user, "", ""); r != nil && r.ACRBehavior == "http500" {
		http.Error(w, "stand-in: injected failure", http.StatusInternalServerError)
		return
	} else if r != nil && r.ACRBehavior == "malformed" {
		reply(w, in) // no response set
		return
	}
	cm, _ := path(in, "request", "decision", "conditionsMap").(map[string]any)
	log.Printf("conditions review user=%q operation=%v object.apiVersion=%v decision=%v", user, adm["operation"], path(adm, "object", "apiVersion"), path(in, "request", "decision"))
	in["response"] = map[string]any{"uid": str(adm["uid"]), "decision": evaluate(cm, adm)}
	reply(w, in)
}

func reply(w http.ResponseWriter, v any) {
	w.Header().Set("Content-Type", "application/json")
	_ = json.NewEncoder(w).Encode(v)
}

// evaluate implements the conditions-map semantics of the Kubernetes reference implementation
// (authorizer.ConditionsMap.Evaluate): a Deny condition that is true or errors gives Deny, then a
// NoOpinion condition that is true or errors gives NoOpinion, then a true Allow condition gives
// Allow (an erroring Allow condition never allows), else NoOpinion.
func evaluate(cm, adm map[string]any) map[string]any {
	if cm == nil {
		return unconditional("Deny", "stand-in: not a conditions map")
	}
	eval := func(effect string) (applied, errored bool) {
		l, _ := cm[effect+"Conditions"].([]any)
		for _, c := range l {
			v, err := evalCondition(str(path(c, "condition")), adm)
			if err != nil {
				errored = true
			} else if v {
				return true, false
			}
		}
		return false, errored
	}
	if a, e := eval("deny"); a || e {
		return unconditional("Deny", "stand-in: deny condition applied or errored")
	}
	if a, e := eval("noOpinion"); a || e {
		return unconditional("NoOpinion", "stand-in: noOpinion condition applied or errored")
	}
	if a, _ := eval("allow"); a {
		return unconditional("Allow", "stand-in: allow condition applied")
	}
	return unconditional("NoOpinion", "stand-in: no condition matched")
}

func evalCondition(cond string, adm map[string]any) (bool, error) {
	if parts := strings.Split(cond, " && "); len(parts) > 1 {
		for _, p := range parts {
			if v, err := evalCondition(p, adm); err != nil || !v {
				return false, err
			}
		}
		return true, nil
	}
	op, arg, _ := strings.Cut(cond, ":")
	// kv compares one key of the labels (field "labels") or data of the object or oldObject.
	kv := func(which, field string) (bool, error) {
		k, v, ok := strings.Cut(arg, "=")
		o, _ := adm[which].(map[string]any)
		if !ok || o == nil {
			return false, fmt.Errorf("cannot evaluate %q on %s", cond, which)
		}
		var m map[string]any
		if field == "labels" {
			m, _ = path(o, "metadata", "labels").(map[string]any)
		} else {
			m, _ = o[field].(map[string]any)
		}
		got, ok := m[k].(string)
		return ok && got == v, nil
	}
	switch op {
	case "true":
		return true, nil
	case "false":
		return false, nil
	case "name-prefix":
		name := str(path(adm["object"], "metadata", "name"))
		if name == "" {
			name = str(adm["name"])
		}
		return strings.HasPrefix(name, arg), nil
	case "label":
		return kv("object", "labels")
	case "old-label":
		return kv("oldObject", "labels")
	case "data":
		return kv("object", "data")
	case "old-data":
		return kv("oldObject", "data")
	case "field":
		return fieldCondition("object", arg, adm)
	case "old-field":
		return fieldCondition("oldObject", arg, adm)
	case "operation":
		return str(adm["operation"]) == arg, nil
	}
	return false, fmt.Errorf("unsupported condition %q", cond)
}

// fieldCondition evaluates "<dotted.path>=<v>" or "<dotted.path><=<n>" on the object or oldObject.
// Path elements that are numbers index into lists. A missing field evaluates to false.
func fieldCondition(which, arg string, adm map[string]any) (bool, error) {
	op := "="
	p, v, ok := strings.Cut(arg, "<=")
	if ok {
		op = "<="
	} else if p, v, ok = strings.Cut(arg, "="); !ok {
		return false, fmt.Errorf("bad field condition %q", arg)
	}
	var cur any = adm[which]
	if cur == nil {
		return false, fmt.Errorf("no %s in admission request", which)
	}
	for _, k := range strings.Split(p, ".") {
		switch c := cur.(type) {
		case map[string]any:
			cur = c[k]
		case []any:
			i, err := strconv.Atoi(k)
			if err != nil || i < 0 || i >= len(c) {
				return false, nil
			}
			cur = c[i]
		default:
			return false, nil
		}
	}
	if cur == nil {
		return false, nil
	}
	if op == "<=" {
		f, ok := cur.(float64)
		limit, err := strconv.ParseFloat(v, 64)
		if err != nil {
			return false, err
		}
		return ok && f <= limit, nil
	}
	return fmt.Sprint(cur) == v, nil
}

// convert serves the CRD conversion fixture (ScalableWidget, example.com): v1 has spec.replicas as
// an integer, v2 has spec.replicas.max. It is a fixture of the harness, not part of any webhook.
func convert(w http.ResponseWriter, r *http.Request) {
	var in map[string]any
	if err := json.NewDecoder(r.Body).Decode(&in); err != nil {
		http.Error(w, err.Error(), http.StatusBadRequest)
		return
	}
	req, _ := in["request"].(map[string]any)
	desired := str(req["desiredAPIVersion"])
	var out []any
	status := map[string]any{"status": "Success"}
	objs, _ := req["objects"].([]any)
	for _, o := range objs {
		obj, _ := o.(map[string]any)
		spec, _ := obj["spec"].(map[string]any)
		cur := str(obj["apiVersion"])
		switch {
		case cur == desired:
		case cur == "example.com/v1" && desired == "example.com/v2":
			if n, ok := spec["replicas"]; ok {
				spec["replicas"] = map[string]any{"max": n}
			}
		case cur == "example.com/v2" && desired == "example.com/v1":
			if m, ok := spec["replicas"].(map[string]any); ok {
				if n, ok := m["max"]; ok {
					spec["replicas"] = n
				} else {
					delete(spec, "replicas")
				}
			}
		default:
			status = map[string]any{"status": "Failed", "message": "unsupported conversion " + cur + " -> " + desired}
		}
		obj["apiVersion"] = desired
		out = append(out, obj)
	}
	in["response"] = map[string]any{"uid": str(req["uid"]), "result": status, "convertedObjects": out}
	reply(w, in)
}
