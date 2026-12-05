def githubStatus(String state, String description, String context = 'Jenkins') {
    sh """
    curl -sL \\
    -X POST \\
    -H "Accept: application/vnd.github+json" \\
    -H "Authorization: Bearer \$GITHUB_TOKEN" \\
    -H "X-GitHub-Api-Version: 2022-11-28" \\
    https://api.github.com/repos/tanndlin/fleet-sim/statuses/\$GIT_COMMIT \\
    -d '{"state":"${state}","description":"${description}","context":"${context}"}'
    """
}

pipeline {
    agent any

    options {
        timeout(time: 30, unit: 'MINUTES')
        timestamps()
    }

    environment {
        GITHUB_TOKEN = credentials('GITHUB_TOKEN')
        DOCKER_VOLS = '-v jenkins_jenkins_home:/var/jenkins_home -v cargo-registry-cache:/usr/local/cargo/registry'
        RUST_IMAGE = 'rust:1.100'
    }

    stages {
        stage('Report pending') {
            steps {
                githubStatus('pending', 'Build in progress')
            }
        }

        stage('Build') {
            steps {
                sh '''
                docker pull $RUST_IMAGE
                docker run --rm $DOCKER_VOLS -w $WORKSPACE $RUST_IMAGE \
                    sh -c "cargo build --all-targets"
                '''
            }
        }

        stage('Checks') {
            parallel {
                stage('Format') {
                    steps {
                        catchError(buildResult: 'FAILURE', stageResult: 'FAILURE') {
                            sh '''
                            docker run --rm $DOCKER_VOLS -w $WORKSPACE $RUST_IMAGE \
                                sh -c "rustup component add rustfmt && cargo fmt -- --check"
                            '''
                        }
                    }
                }

                stage('Lint') {
                    steps {
                        catchError(buildResult: 'FAILURE', stageResult: 'FAILURE') {
                            sh '''
                            docker run --rm $DOCKER_VOLS -w $WORKSPACE $RUST_IMAGE \
                                sh -c "rustup component add clippy && cargo clippy --all-targets --target-dir target/clippy -- -D warnings -D clippy::pedantic"
                            '''
                        }
                    }
                }

                stage('Test') {
                    steps {
                        sh '''
                        docker run --rm $DOCKER_VOLS -w $WORKSPACE $RUST_IMAGE \
                            sh -c "curl -LsSf https://get.nexte.st/latest/linux | tar zxf - -C /usr/local/cargo/bin \
                                && cargo nextest run --profile ci"
                        '''
                    }
                    post {
                        always {
                            junit allowEmptyResults: true, testResults: 'target/nextest/ci/junit.xml'
                        }
                    }
                }

                stage('Coverage') {
                    steps {
                        sh '''
                        docker run --rm $DOCKER_VOLS -w $WORKSPACE $RUST_IMAGE \
                            sh -c "curl -LsSf https://github.com/xd009642/tarpaulin/releases/latest/download/cargo-tarpaulin-x86_64-unknown-linux-gnu.tar.gz | tar zxf - -C /usr/local/cargo/bin \
                                && cargo tarpaulin --engine llvm --skip-clean --target-dir target/tarpaulin --out Xml --output-dir target/tarpaulin"
                        '''
                    }
                    post {
                        success {
                            recordCoverage(
                                tools: [[parser: 'COBERTURA', pattern: 'target/tarpaulin/cobertura.xml']],
                                sourceCodeRetention: 'EVERY_BUILD'
                            )
                        }
                    }
                }

                stage('Design doc') {
                    steps {
                        sh '''
                        docker run --rm $DOCKER_VOLS -v tectonic-cache:/root/.cache/Tectonic -e DEBIAN_FRONTEND=noninteractive -w $WORKSPACE $RUST_IMAGE \
                            sh -c "apt-get update -qq && apt-get install -y -qq --no-install-recommends python3-pygments \
                                && curl -LsSf https://github.com/tectonic-typesetting/tectonic/releases/download/tectonic%400.17.0/tectonic-0.17.0-x86_64-unknown-linux-musl.tar.gz | tar zxf - -C /usr/local/bin \
                                && mkdir -p doc/build \
                                && tectonic -X compile doc/design.tex --outdir doc/build -Z shell-escape"
                        '''
                    }
                    post {
                        success {
                            archiveArtifacts artifacts: 'doc/build/design.pdf', fingerprint: true
                            script {
                                // Publish the latest PDF to the design-doc branch (master only)
                                if (env.GIT_BRANCH ==~ /(origin\/)?master/) {
                                    sh '''
                                    PUBLISH_DIR=$(mktemp -d)
                                    trap 'rm -rf "$PUBLISH_DIR"' EXIT
                                    cp doc/build/design.pdf "$PUBLISH_DIR/"
                                    cd "$PUBLISH_DIR"
                                    git init -q -b design-doc
                                    git add design.pdf
                                    git -c user.name="Jenkins" -c user.email="jenkins@localhost" \
                                        commit -q -m "Design doc from $GIT_COMMIT"
                                    git push -q -f "https://x-access-token:$GITHUB_TOKEN@github.com/tanndlin/fleet-sim.git" design-doc
                                    '''
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    post {
        success {
            githubStatus('success', 'Build succeeded')
        }
        unsuccessful {
            githubStatus('failure', 'Build failed')
        }
    }
}
