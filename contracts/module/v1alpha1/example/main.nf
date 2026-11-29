// Static skeleton in nf-core/modules layout for the baqueano module contract (v1alpha1).
// NOT RUNNABLE: no test runs it and the container tag is a placeholder.
// The pipeline sets task.ext.agent_url (from its own parameter) to call a remote A2A agent;
// when it is empty the task starts baqueano-agent on 127.0.0.1:${A2A_PORT}.

process BAQUEANO_EXAMPLE {
    tag "$meta.id"
    label 'process_single'
    container 'baqueano-agent:TAG'

    input:
    tuple val(meta), path(input_json)

    output:
    tuple val(meta), path("*.json"), emit: result
    path "versions.yml"            , emit: versions

    script:
    def prefix    = task.ext.prefix ?: "${meta.id}"
    def args      = task.ext.args ?: ''
    def agent_url = task.ext.agent_url ?: ''
    def a2a_port  = task.ext.a2a_port ?: 8080
    """
    if [ -z "${agent_url}" ]; then
        A2A_PORT=${a2a_port} baqueano-agent &
        agent_pid=\$!
        trap 'kill \$agent_pid' EXIT
        url="http://127.0.0.1:${a2a_port}"
    else
        url="${agent_url}"
    fi

    baqueano-a2a send --agent "\$url" --input ${input_json} --output ${prefix}.json ${args}

    cat <<-END_VERSIONS > versions.yml
    "${task.process}":
        baqueano-a2a: contract-v1alpha1
    END_VERSIONS
    """
}
