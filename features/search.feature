Feature: Finding local projects
  As a developer
  I want to find projects by name or description
  So that I can revisit a checkout safely

  Scenario: Partial name
    Given a folder name and another project description contain "lunar"
    When the developer searches for "lun"
    Then the folder match comes first

  Scenario: Untrusted documentation
    Given a README contains remote images and scripts
    When the developer reads the preview
    Then no remote content loads
    And no scripts run

  Scenario: Consistent inventory
    Given the same configured roots
    When the developer compares the desktop and command line
    Then the same checkout identities appear
    And project files remain unchanged

  Scenario: Distinguish a copy from a commit
    Given a recently copied project has no known commit date
    When the developer compares the project dates
    Then the commit date remains unknown

  @pa_7_1
  Scenario: Recover a search hidden by an age filter
    Given a recent project matches "lunar" in the selected root
    And the Older filter leaves no matches
    When the developer clears the age filter from the empty results
    Then the matching project appears without retyping "lunar"
    And the search stays in the selected root
