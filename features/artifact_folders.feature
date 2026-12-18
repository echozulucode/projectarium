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
    Given a local Python environment contains verified installed packages and interpreter caches
    When I confirm permanent cleanup of the environment
    Then the environment is deleted without retaining a copy
    And source files outside the environment stay in place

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
      | a Python wheel with verified type stubs  | .venv        |
      | Cargo test, benchmark and example builds | target       |

  Scenario Outline: Unknown additions stay protected
    Given a generated folder contains <unexpected work>
    When the developer requests cleanup
    Then the entire folder is ineligible

    Examples:
      | unexpected work                              |
      | an undeclared module under an npm wildcard   |
      | a Python extension with a mismatched digest  |
      | notes in the temporary Cargo test directory  |
