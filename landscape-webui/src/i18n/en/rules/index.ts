export default {
  scope_direct: "Direct",
  scope_proxy: "Proxy",
  scope_block: "Block",
  title_direct: "Direct rules",
  title_proxy: "Proxy rules",
  title_block: "Block rules",
  lede: "From {kind} · {file} · {total} entries",
  lede_none: "No proxy kernel enabled · rule entries unavailable",
  act_rule_chain: "Rule chain trace",
  meta: "Showing {shown} of {total} in this group · {all} across three",
  search: "Search type / match / target",
  col_index: "#",
  col_type: "Type",
  col_value: "Match",
  col_target: "Target",
  col_scope: "Group",
  empty_title: "No rules to list",
  empty_hint:
    "The enabled proxy kernel config has no rule entries on this host.",
  empty_filter_title: "No matching rules",
  empty_filter_hint: "Adjust the search term, or clear it to see all.",
  err_title: "Rules unavailable",
  err_hint: "Cannot read the rule list · {err}",
  truncated:
    "Only the first {shown} of {total} in this group are listed; narrow by group or search",
  empty_apps: "Open App Management",
  anchor_what:
    "The rule entries inside the proxy kernel, grouped as direct / proxy / block; the entries come from the kernel config and this page is read-only.",
  anchor_layer:
    "The innermost step: a Flow picks the egress, and only after traffic lands on the proxy do these entries get matched one by one.",
  anchor_impact:
    "Traffic that entered the proxy: whichever rule matches decides direct, proxy or block.",
  anchor_effective_loading: "Loading kernel rules…",
  anchor_effective_unknown: "Rule list not loaded yet (unknown)",
  anchor_effective_loaded:
    "{group} group {n} entries · {all} across three groups · source {kind}",
  anchor_step_egress: "Egress",
  anchor_step_kernel: "Proxy kernel",
  anchor_step_rule: "Rule entry",
  anchor_step_verdict: "Verdict",
};
