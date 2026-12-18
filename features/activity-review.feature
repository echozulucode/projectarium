Feature: Identify quiet projects without granting cleanup permission
  Scenario: Browse without a blank inspector
    Given a selected project with an open details panel
    When I select another project
    Then the details stay visible without a blank flash or shifting the results
    And no previous README is presented as the new project

  Scenario: Find quiet projects across roots
    Given one root contains a folder with only old source dates
    And another root contains a recent project
    And a third root is offline
    When background checks finish for the available roots
    Then the Older filter includes the old folder
    And the recent project and offline records are excluded
    And I can separately review possible local changes

  Scenario: A keep marker overrides review
    Given a confirmed quarantine selection
    When a .projectarium-keep marker appears in a parent directory
    Then the selected file remains in place
