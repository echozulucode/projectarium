Feature: Add a project root in one step
  Scenario: Discover Git projects without a setup form
    Given an open project catalog
    When I choose Add root
    Then the system folder picker opens immediately
    When I select a new root
    Then scanning starts with Git discovery
    And standalone README folders and nested repositories are off

  Scenario: Change an existing root
    Given a selected root using default discovery
    When I enable standalone README folders in Root settings
    And I save and refresh
    Then the root includes folder projects
    And ignored reference repositories remain hidden
