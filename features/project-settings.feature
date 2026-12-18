Feature: Browse all projects and choose which to revisit
  As a developer reviewing my collection
  I want faster background checks and a saved inactivity preference
  So that I can spot older projects without hiding recent work

  Scenario: A quiet project becomes active
    Given a quiet checkout gained a recent commit
    When the library refreshes
    Then its activity reflects the new commit

  Scenario: Change the inactivity threshold
    Given my library has older and recent projects
    When I save a different inactivity threshold and reopen the library
    Then I see all projects
    And my saved threshold applies when I filter for older projects

  Scenario: Locate preserved work
    Given an archive from an earlier version
    When I approve another verified archive
    Then the new bundle is in the dedicated archive location
    And both receipts are available in archive history

  Scenario: Related checkouts can differ
    Given two copies share an origin
    When I compare their local work
    Then neither copy is offered for automatic removal
