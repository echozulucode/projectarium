Feature: Add a project root in one step
  Scenario: Discover Git projects without a setup form
    Given an open project catalog
    When I choose Add root
    Then the system folder picker opens immediately

  Scenario: Use the default discovery rules
    Given I opened the folder picker from Add root
    When I select a new root
    Then scanning starts with Git discovery
    And standalone folder projects and nested repositories are included

  Scenario: Change an existing root
    Given a selected root using default discovery
    When I turn off standalone folder projects in Root settings
    And I save and refresh
    Then the root lists only Git projects
    And ignored reference repositories remain hidden

  @pa_7_1
  Scenario: Distinguish a disconnected root from an empty scan
    Given a root with no saved projects is offline
    When I open that root
    Then I see an incomplete scan and a retry option
    And I am not prompted to add a project there

  @pa_7_1
  Scenario: Keep a project missed by the first scan
    Given a completed scan found no Git projects under my chosen root
    When I choose to add an individual project from the empty results
    Then the folder picker starts at that root
    And I can include one folder without enabling discovery for its siblings
