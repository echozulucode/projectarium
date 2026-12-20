Feature: Review complete build and dependency folders
  As a developer
  I want one choice per generated folder
  So that I can clean old output without reading a file inventory

  Scenario: Clean an interrupted Rust build
    Given a local Cargo target contains fingerprints, diagnostics and partial incremental output
    When I review build artifacts
    Then I see the entire target as one preselected choice
    And I see its total size without a list of member files

  Scenario: Clean installed JavaScript packages
    Given local dependencies include scoped packages, compiled modules and documentation
    When I confirm permanent cleanup of the verified dependency folder
    Then the complete folder is deleted
    And the receipt records one deletion

  Scenario: Clean a Python environment
    Given a local Python environment contains installed packages, caches and scratch files
    When I confirm permanent cleanup of the environment
    Then the environment is deleted without retaining a copy
    And source files outside the environment stay in place

  Scenario Outline: Recognize a Python environment by its marker, not its name
    Given a project folder that <marker>
    When I review <scope>
    Then the folder appears as one preselected choice
    And nothing inside it is listed or checked against .gitignore

    Examples:
      | marker                              | scope       |
      | venv or virtualenv created          | Clean       |
      | venv or virtualenv created          | Deep clean  |
      | conda created, outside .gitignore   | Clean       |

  Scenario: Clean Unity's package cache
    Given a Unity project has downloaded packages in its package cache
    When I review Clean
    Then the package cache appears as one preselected choice
    And the rest of the Unity library folder stays

  Scenario: A folder only named like an environment is ordinary content
    Given a project has a folder named env without an environment marker
    When I review Clean
    Then that folder is not offered for cleanup

  Scenario: A tracked environment stays
    Given a Python environment has a file tracked by Git
    When I review Clean
    Then the environment is protected with the reason

  Scenario: Protect unique work in a generated folder
    Given a generated folder also contains unrecognized personal work
    When I review cleanup
    Then I see the reason the whole folder cannot be deleted
    And the personal work stays in place

  Scenario: Stop on drift
    Given I have reviewed a build folder
    When a build changes its contents before deletion
    Then the earlier approval cannot delete the folder

  Scenario Outline: Review additional tool outputs
    Given a project contains <output>
    When the developer reviews generated folders
    Then <folder> appears as one preselected choice

    Examples:
      | output                                   | folder       |
      | browser and typed npm entry points       | node_modules |
      | Cargo test, benchmark and example builds | target       |

  Scenario Outline: Unknown additions stay protected
    Given a generated folder contains <unexpected work>
    When the developer requests cleanup
    Then the entire folder is ineligible

    Examples:
      | unexpected work                              |
      | an undeclared module under an npm wildcard   |
      | notes in the temporary Cargo test directory  |

  Scenario: Clean Next.js build output
    Given a Next.js project has build output with its cache
    When I review Clean
    Then the build output appears as one preselected choice

  Scenario: A second Next.js build folder is cleaned
    Given a Next.js project also builds into a folder with another name
    When I review the project for Clean
    Then that build folder is offered as one folder

  Scenario: Packages installed with links are cleaned as one folder
    Given a project's packages were installed by a package manager that links into a shared store
    When I clean the project
    Then the packages folder is deleted
    And the shared store is left untouched

  @pa_8_9
  Scenario: A package ships sample settings and database scripts
    Given installed packages include sample credentials and database scripts
    When I review Clean or Deep clean
    Then the package folder is offered as a whole
    And the project's own private settings stay protected

  @pa_8_9
  Scenario: The build tool removed the selected output
    Given I selected a generated folder that the build tool has since removed
    When I confirm Clean
    Then the receipt shows that the folder was already gone
    And no freed space is attributed to it

  @pa_8_9
  Scenario: A saved estimate is still useful after a long break
    Given I have a saved estimate for an unchanged project
    When I reopen Clean after a long break
    Then the review shows my saved estimate
    And I can request a fresh measurement

  @pa_8_5
  Scenario: Recognizable generated folders
    Given a project has a separate build folder with its tool's output markers
    When I review Clean
    Then I can select the entire build folder
    And a similarly named source folder is left alone

  @pa_8_6
  Scenario: A dependency tree contains a bare repository
    Given I keep a bare Git repository inside a dependency folder
    When I review Clean or Deep clean
    Then the entire dependency folder is kept
    And the review explains that it contains a repository

  @pa_8_6
  Scenario: Clean compiler output from a mixed workspace
    Given my workspace contains .NET, Gradle and Flutter compiler output
    And a similarly named folder contains my source
    When I confirm the recommended cleanup once
    Then the recognized output is removed together
    And my source stays in place
